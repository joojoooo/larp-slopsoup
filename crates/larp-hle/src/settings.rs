//! The layer's settings for the title (`larp_game::settings`): the
//! settings file beside the saves, the values it gives put into the
//! title's settings blocks at the title's own points, and the menu over
//! the game that changes them (F10).
//!
//! How a value reaches the title: at the entry of every
//! `frame_settings_mgr_apply` ([`applying`]), the block the title is about
//! to make current gets every value of ours, so the boot apply has them
//! before anything reads them. What this run puts in is fixed at the start
//! for an option that takes effect at the next start. An option that takes
//! effect while the title runs is changed the way the title's menu pages
//! change a setting: at the entry of the condition of the settings
//! manager's update ([`asking`]), which the title asks every frame, a copy
//! of the current block with the new value goes to the manager's set. The set keeps it as
//! pending, which the update then commits through the apply, or, for a
//! field of the title's restart list, as restart-pending with a frame
//! reset asked for, which the render thread commits at its next frame
//! boundary before it makes the renderer's resources again
//! (`larp_game::settings::When::Reset`).

mod file;
mod menu;
mod text_edit;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use larp_core::config::{Ini, LAUNCH_SECTION, SettingsFile, is_menu_section};
use larp_core::startup;
use larp_game::hooks::SettingsManager;
use larp_game::settings::{
    BLOCK_SIZE, Kind, PS5_PRESET_TITLE_KEYS, Page, SETTINGS, Setting, Target, When, size, size_of,
};

pub use menu::{
    BACK, CONFIRM, DOWN, FIRST_PERSON, LEFT, NEXT_PAGE, PREV_PAGE, RIGHT, TOGGLE, UP, is_open,
};
pub(crate) use menu::{InputFilter, input};

/// An option's value: one of its choices, or `None`, the title's own (the
/// layer's, for one of the layer's options).
type Pick = Option<Picked>;
const DEFAULT_FRAME_RATE: u32 = 60;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Picked {
    Choice(usize),
    Number(f64),
}

impl Picked {
    fn value(self, def: &Setting) -> f64 {
        match self {
            Self::Choice(i) => def.choices[i].value,
            Self::Number(value) => value,
        }
    }

    fn text(self, def: &Setting) -> String {
        match self {
            Self::Choice(i) => def.choices[i].text.to_owned(),
            Self::Number(value) => value.to_string(),
        }
    }
}

struct Opt {
    def: &'static Setting,
    /// The file's value.
    wanted: Pick,
    /// What this run puts into the title: the file's value at the start for
    /// an option that takes effect at the next start, the last one given to
    /// the title for one that takes effect at once.
    running: Pick,
    /// A change of an option that takes effect at once, waiting for the
    /// manager's next update.
    queued: Option<Pick>,
    /// The title's own value as its blocks carry it where ours is not in
    /// them (read at its first apply for every option).
    title: Option<f64>,
}

impl Opt {
    /// The number this run writes, if any.
    fn written(&self) -> Option<f64> {
        self.running.map(|value| value.value(self.def)).or_else(|| self.default_number())
    }

    fn default_number(&self) -> Option<f64> {
        let label = match self.def.key {
            "frame_rate" => return Some(f64::from(DEFAULT_FRAME_RATE)),
            "taa" => {
                return Some(default_taa(
                    larp_gpu::dlss::external_active(),
                    startup::value("keep_game_taa") != Some("0"),
                ));
            }
            "vignette" | "motion_blur" | "depth_of_field" | "heat_haze" => "off",
            "ultimate_edition" | "borderless" => "on",
            "upscaler" => "fsr",
            "upscaler_mode" => "balanced",
            "upscaler_sharpening" => "0.5",
            "frame_generation" => "2x",
            "frame_generator" => "xess",
            "resolution" => "2560x1440",
            "legacy_mul" => startup::DEFAULT_LEGACY_MUL,
            _ => return None,
        };
        self.def
            .choices
            .iter()
            .find(|choice| choice.text == label)
            .map(|choice| choice.value)
    }

    /// When a change takes effect in this run. One of the layer's own
    /// options does not go through the title's settings manager.
    fn when(&self, live: bool) -> When {
        match self.def.when {
            When::Now | When::Reset
                if !live && (self.def.target.in_block() || self.def.target == Target::Ps5Preset) =>
            {
                When::Start("no hook of the condition of the settings manager's update")
            }
            When::Reset if matches!(self.def.target, Target::Upscaler | Target::UpscalerScale | Target::FsrVersion) && !larp_gpu::dlss::live() => {
                When::Start("no external upscaler is available, or the game's frame reset is not hooked")
            }
            w => w,
        }
    }

    fn text(&self, pick: Pick) -> String {
        match pick {
            Some(value) => value.text(self.def),
            None if let Some(value) = self.default_number() => {
                format!("default ({})", self.number(value))
            }
            None if let Some(ours) = self.def.target.layer_default() => format!("default ({ours})"),
            None => match self.title {
                Some(v) => format!("title ({})", self.number(v)),
                None => "title".to_owned(),
            },
        }
    }

    /// Display text for the F10 overlay menu (localised, unlike [`Self::text`]).
    fn display_text(&self, pick: Pick) -> String {
        match pick {
            Some(value) => display_choice(self.def.target, &value.text(self.def)),
            None if let Some(value) = self.default_number() => {
                let default_word = larp_core::i18n::text("menu.value.default");
                let label = display_choice(self.def.target, &self.number(value));
                format!("{default_word} ({label})")
            }
            None if let Some(ours) = self.def.target.layer_default() => {
                let default_word = larp_core::i18n::text("menu.value.default");
                let ours_label = display_choice(self.def.target, ours);
                format!("{default_word} ({ours_label})")
            }
            None => {
                let title_word = larp_core::i18n::text("menu.value.title");
                match self.title {
                    Some(v) => format!("{title_word} ({})", self.number(v)),
                    None => title_word.to_owned(),
                }
            }
        }
    }

    /// A number as its choice's text if one has it.
    fn number(&self, v: f64) -> String {
        if let Some(c) = self.def.choices.iter().find(|c| (c.value - v).abs() < 1e-4) {
            return c.text.to_owned();
        }
        if let Target::OutputSize { .. } = self.def.target {
            let (w, h) = size_of(v);
            return format!("{w}x{h}");
        }
        let t = format!("{v:.3}");
        t.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

struct State {
    file: SettingsFile,
    opts: Vec<Opt>,
    startup: Option<Vec<Option<String>>>,
    menu: menu::Menu,
    /// The title's settings manager as the hooks found it, and whether its
    /// update is hooked (changes at once).
    manager: Option<&'static SettingsManager>,
    live: bool,
    /// The title's first apply was seen.
    applied: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
/// A change waits for the manager's update: the one thing the update's
/// hook reads while none does.
static QUEUED: AtomicBool = AtomicBool::new(false);
/// Whether the F10 settings menu overlay is currently open (lock-free read).
static MENU_OPEN: AtomicBool = AtomicBool::new(false);

pub(super) fn menu_open() -> bool {
    MENU_OPEN.load(Ordering::Relaxed)
}

fn default_taa(external_upscaler_active: bool, keep_taa: bool) -> f64 {
    if external_upscaler_active && !keep_taa {
        0.0
    } else {
        1.0
    }
}

pub(super) fn set_menu_open(open: bool) {
    MENU_OPEN.store(open, Ordering::Relaxed);
    larp_gpu::dlssfg::set_settings_open(open);
}

fn state() -> std::sync::MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The choice of `s` whose text is `value` (any case) or whose number it
/// is; `Some(None)` for `default`, `None` if it is neither.
fn parse(s: &Setting, value: &str) -> Option<Pick> {
    // Older settings files used the same retired choice for both selectors.
    let upscaling_selector = matches!(s.target, Target::Upscaler | Target::FrameGenerator);
    if value.eq_ignore_ascii_case("default") || (upscaling_selector && value.eq_ignore_ascii_case("dlss")) {
        return Some(None);
    }
    if s.target == Target::FsrVersion && value.eq_ignore_ascii_case("cyboman") {
        return s.choices
            .iter()
            .position(|c| c.text == "cyboman_exact")
            .map(|i| Some(Picked::Choice(i)));
    }
    if let Some(i) = s
        .choices
        .iter()
        .position(|c| c.text.eq_ignore_ascii_case(value))
    {
        return Some(Some(Picked::Choice(i)));
    }
    let n = value.parse::<f64>().ok()?;
    if upscaling_selector && (n - 1.0).abs() < 1e-4 {
        return Some(None);
    }
    let preset = s.choices
        .iter()
        .position(|c| (c.value - n).abs() < 1e-4)
        .map(Picked::Choice);
    if preset.is_some() {
        return Some(preset);
    }
    let (min, max) = numeric_range(s)?;
    ((min..=max).contains(&n) && (s.key != "frame_rate" || n.fract() == 0.0))
        .then_some(Some(Picked::Number(n)))
}

fn numeric_range(setting: &Setting) -> Option<(f64, f64)> {
    match (setting.key, setting.target) {
        ("frame_rate", _) => Some((1.0, 1000.0)),
        (_, Target::UpscalerScale) => Some((0.33, 1.0)),
        (_, Target::Sharpening) => Some((0.0, 1.0)),
        (_, Target::Exposure) => Some((-2.0, 2.0)),
        (_, Target::FirstPersonFov | Target::FirstPersonVehicleFov) => Some((70.0, 120.0)),
        _ => None,
    }
}

/// Gives the layer the value of one of its own options that takes effect
/// while the title runs (`None`: its default); nothing for the others.
fn ours(target: Target, value: Option<f64>) {
    use larp_gpu::reflex::{self, Mode};
    match target {
        Target::Reflex => reflex::set(match value {
            Some(0.0) => Mode::Off,
            Some(2.0) => Mode::Boost,
            _ => Mode::On,
        }),
        Target::AntiLag2 => {
            use larp_gpu::antilag::{self, Mode};
            antilag::set(match value {
                None => Mode::Auto,
                Some(1.0) => Mode::On,
                Some(_) => Mode::Off,
            });
        }
        Target::FrameGeneration => {
            larp_gpu::dlssfg::ask(value.unwrap_or(0.0) as u32);
        }
        Target::Upscaler => larp_gpu::dlss::ask_upscaler(value.map(|v| v as u32)),
        Target::FsrVersion => larp_gpu::fsr::ask_version(match value.map(|v| v as u32) {
            Some(3) => larp_gpu::fsr::VersionChoice::Fsr3,
            Some(4) => larp_gpu::fsr::VersionChoice::Fsr4,
            Some(5) => larp_gpu::fsr::VersionChoice::Cyboman(larp_gpu::ffx::CybomanVariant::Exact),
            Some(6) => larp_gpu::fsr::VersionChoice::Cyboman(larp_gpu::ffx::CybomanVariant::LiteExact),
            _ => larp_gpu::fsr::VersionChoice::Auto,
        }),
        Target::UpscalerScale => larp_gpu::dlss::ask_scale(value.unwrap_or(0.5)),
        Target::Sharpening => larp_gpu::sharpen::ask(value.unwrap_or(0.0)),
        Target::Exposure => larp_gpu::planes::ask_exposure(value.unwrap_or(0.0)),
        Target::DepthOfField => larp_gpu::shader_cache::set_depth_of_field(value == Some(1.0)),
        Target::Vignette => crate::vignette::set_disabled(value == Some(0.0)),
        Target::HeatHaze => larp_gpu::pipeline::set_heat_haze(value == Some(1.0)),
        Target::WeatherFix => crate::weather::set(value.map(|value| value == 1.0)),
        Target::Borderless => larp_gpu::ask_borderless(value.map(|v| v >= 0.5)),
        Target::FrameGenerator => larp_gpu::dlssfg::ask_generator(value.map(|v| v as u32)),
        Target::TextureDetail => larp_gpu::cardmem::ask_texture_drop(value.unwrap_or(0.0) as u32),
        Target::FirstPerson => crate::firstperson::set(value == Some(1.0)),
        Target::FirstPersonFov => crate::firstperson::set_fov(value.filter(|v| *v >= 70.0).map(|v| v as f32)),
        Target::FirstPersonVehicleFov => crate::firstperson::set_vehicle_fov(match value {
            None => crate::firstperson::VehicleFov::Follow,
            Some(v) if v < 0.0 => crate::firstperson::VehicleFov::Follow,
            Some(v) if v < 70.0 => crate::firstperson::VehicleFov::Title,
            Some(v) => crate::firstperson::VehicleFov::Fixed(v as f32),
        }),
        Target::Hdr => {
            if value == Some(1.0) {
                larp_gpu::hdr::enable();
            }
        }
        Target::DarnerMouse => crate::modules::gameinput::mnk::set_enabled(value == Some(1.0)),
        Target::RightStickKey(direction) => crate::modules::gameinput::set_stick_key(direction, value.map(|v| v as u8)),
        Target::Language => {
            const LANG_TAGS: [&str; 7] = ["en", "de", "fr", "pl", "tr", "zh-CN", "zh-TW"];
            let tag = match value {
                Some(v) if v >= 0.0 => LANG_TAGS.get(v as usize).copied(),
                _ => None,
            };
            larp_core::i18n::set_language(tag);
        }
        Target::UltimateEdition
        | Target::WorldSmith
        | Target::Kerosene
        | Target::LegacyMul
        | Target::Ps5Preset
        | Target::Field { .. }
        | Target::OutputSize { .. } => {}
    }
}

fn display_choice(target: Target, text: &str) -> String {
    if target == Target::Language {
        return larp_core::i18n::language_name(text).unwrap_or(text).to_owned();
    }
    let key = match text {
        "off" => Some("menu.choice.off"),
        "on" => Some("menu.choice.on"),
        "low" => Some("menu.choice.low"),
        "medium" => Some("menu.choice.medium"),
        "high" => Some("menu.choice.high"),
        "ultra" => Some("menu.choice.ultra"),
        "native" => Some("menu.choice.native"),
        "quality" => Some("menu.choice.quality"),
        "balanced" => Some("menu.choice.balanced"),
        "performance" => Some("menu.choice.performance"),
        "ultra performance" => Some("menu.choice.ultra_performance"),
        "boost" => Some("menu.choice.boost"),
        "full" => Some("menu.choice.full"),
        "1 level down" => Some("menu.choice.1_level_down"),
        "2 levels down" => Some("menu.choice.2_levels_down"),
        "auto" => Some("menu.choice.auto"),
        "mvfg" => Some("menu.choice.mvfg"),
        "xess" => Some("menu.choice.xess"),
        "fsr3" => Some("menu.choice.fsr3"),
        "fsr4" => Some("menu.choice.fsr4"),
        "cyboman_exact" => Some("menu.choice.cyboman_exact"),
        "cyboman_lite_exact" => Some("menu.choice.cyboman_lite_exact"),
        "title" => Some("menu.value.title"),
        "same as 1P FOV" => Some("menu.choice.same_as_1p_fov"),
        "exact" => Some("menu.choice.exact"),
        "data" => Some("menu.choice.data"),
        _ => None,
    };
    key.map_or_else(|| text.to_owned(), |k| larp_core::i18n::text(k).to_owned())
}

/// How one of the layer's own options stands, where it can say: a line
/// for the menu, empty with nothing to say.
fn ours_status(target: Target) -> String {
    match target {
        Target::Reflex => larp_gpu::reflex::status(),
        Target::AntiLag2 => larp_gpu::antilag::status(),
        Target::FrameGeneration => larp_gpu::dlssfg::status(),
        Target::Upscaler | Target::UpscalerScale | Target::FsrVersion => larp_gpu::dlss::status(),
        Target::Sharpening => larp_gpu::sharpen::status(),
        Target::Exposure => larp_gpu::planes::exposure_status(),
        Target::FrameGenerator => larp_gpu::dlssfg::status(),
        Target::TextureDetail => larp_gpu::cardmem::texture_drop_status(),
        Target::WeatherFix => crate::weather::status(),
        Target::Language | Target::Borderless | Target::DepthOfField | Target::Vignette | Target::HeatHaze | Target::FirstPerson | Target::FirstPersonFov | Target::FirstPersonVehicleFov | Target::Hdr | Target::UltimateEdition | Target::WorldSmith | Target::Kerosene | Target::LegacyMul | Target::DarnerMouse | Target::RightStickKey(_) | Target::Ps5Preset | Target::Field { .. } | Target::OutputSize { .. } => {
            String::new()
        }
    }
}

pub fn save_launch(game_dir: &str, console: &str) -> std::io::Result<()> {
    let mut file = startup::settings_file().expect("settings initialized").clone();
    file.update(|document, exists| {
        if !exists {
            *document = Ini::parse(&file::default_text());
        }
        document.set(LAUNCH_SECTION, "game_dir", game_dir);
        document.set(LAUNCH_SECTION, "console", console);
    })
}

fn reset_settings(s: &mut State) -> std::io::Result<()> {
    s.file.replace(Ini::parse(&file::default_text()))?;
    for opt in &mut s.opts {
        opt.wanted = None;
    }
    if let Some(values) = &mut s.startup {
        values.fill(None);
    }
    Ok(())
}

/// Applies the 13 PS5 Pro preset title keys at startup when `ps5_preset = on`
/// and those keys are left at `default` (`None`).
fn apply_ps5_preset_at_load(opts: &mut [Opt]) {
    let enabled = opts
        .iter()
        .any(|o| o.def.target == Target::Ps5Preset && o.wanted.is_some_and(|pick| pick.value(o.def) == 1.0));
    if !enabled {
        return;
    }
    for &(key, value) in PS5_PRESET_TITLE_KEYS {
        let Some(opt) = opts.iter_mut().find(|o| o.def.key == key) else {
            continue;
        };
        if opt.wanted.is_none() {
            opt.wanted = parse(opt.def, value).flatten();
        }
    }
}

/// Toggles the PS5 Pro title-key preset (`enable` writes and queues the 13
/// raised/enabled `Advanced` keys; `!enable` resets them to `default` so the
/// title's own values are restored).
fn toggle_ps5_preset(s: &mut State, o: usize, enable: bool) -> bool {
    let to = Some(Picked::Choice(usize::from(enable)));
    let was = s.opts[o].text(s.opts[o].wanted);
    let preset_def = s.opts[o].def;
    let preset_value = to.expect("choice").text(preset_def);
    if let Err(e) = s.file.update(|document, _| {
        document.set_menu(file::section(preset_def.page), preset_def.key, &preset_value);
        for &(key, value) in PS5_PRESET_TITLE_KEYS {
            let written = if enable { value } else { "default" };
            document.set_menu(file::section(Page::Advanced), key, written);
        }
    }) {
        tracing::warn!("settings: {} could not be written ({e})", s.file.path().display());
        return false;
    }
    s.opts[o].wanted = to;
    if s.live {
        s.opts[o].running = to;
    }
    let mut queued_any = false;
    for &(key, value) in PS5_PRESET_TITLE_KEYS {
        let Some(opt) = s.opts.iter_mut().find(|opt| opt.def.key == key) else {
            continue;
        };
        let target_pick = if enable {
            parse(opt.def, value).flatten()
        } else {
            None
        };
        if opt.wanted == target_pick {
            continue;
        }
        opt.wanted = target_pick;
        if matches!(opt.when(s.live), When::Now | When::Reset) {
            opt.queued = Some(target_pick);
            queued_any = true;
        }
    }
    if queued_any {
        QUEUED.store(true, Ordering::Release);
    }
    let when = match s.opts[o].when(s.live) {
        When::Now | When::Reset => "at once, by the title's frame reset".to_owned(),
        When::Start(why) => format!("at the next start ({why})"),
    };
    println!(
        "settings       menu: {} {} -> {}, {when}; written to {}",
        preset_def.key,
        was,
        s.opts[o].text(to),
        s.file.path().display(),
    );
    true
}

/// Apply a menu change to the current file so edits to launch options and
/// bindings made while the game was open are preserved.
fn save_setting(file: &mut SettingsFile, setting: &Setting, value: &str) -> std::io::Result<()> {
    file.update(|document, _| document.set_menu(file::section(setting.page), setting.key, value))
}

fn save_startup(file: &mut SettingsFile, setting: &startup::Setting, value: &str) -> std::io::Result<()> {
    file.update(|document, _| document.set(setting.section, setting.key, value))
}

/// Returns the output resolution `(width, height)` to apply at startup.
pub fn requested_resolution() -> Option<(u32, u32)> {
    let guard = state();
    let s = guard.as_ref()?;
    for o in &s.opts {
        if matches!(o.def.target, Target::OutputSize { .. }) {
            if let Some(v) = o.written() {
                return Some(size_of(v));
            }
        }
    }
    None
}

/// Whether a startup switch is enabled for this run.
pub fn enabled_at_start(target: Target) -> bool {
    state().as_ref().is_some_and(|s| {
        s.opts.iter().any(|o| o.def.target == target && o.written() == Some(1.0))
    })
}

/// Show that the requested trainer was unavailable when the title started.
pub fn trainer_unavailable(target: Target) {
    let mut guard = state();
    if let Some(opt) = guard.as_mut().and_then(|s| {
        s.opts.iter_mut().find(|o| o.def.target == target)
    }) {
        opt.running = Some(Picked::Choice(0));
    }
}

/// Applies the startup snapshot and prepares the F10 editor.
pub fn load() {
    let mut file = startup::settings_file().expect("settings initialized").clone();
    if !file.exists() {
        match file.update(|document, exists| {
            if !exists {
                *document = Ini::parse(&file::default_text());
            }
        }) {
            Ok(()) => println!("settings       {} written with its defaults", file.path().display()),
            Err(error) => tracing::warn!(%error, path = %file.path().display(), "settings: using defaults"),
        }
    }
    let path = file.path();
    let mut opts: Vec<Opt> = SETTINGS
        .iter()
        .map(|def| Opt {
            def,
            wanted: None,
            running: None,
            queued: None,
            title: None,
        })
        .collect();
    for line in file.document().invalid_menu_lines() {
        tracing::warn!(
            "settings: {} line {line}: not a `key = value` line, ignored",
            path.display()
        );
    }
    for e in file.document().entries().filter(|entry| is_menu_section(entry.section)) {
        let Some(o) = opts.iter_mut().find(|o| o.def.key.eq_ignore_ascii_case(e.key)) else {
            tracing::warn!(
                "settings: {} line {}: unknown key `{}`, ignored",
                path.display(),
                e.line,
                e.key
            );
            continue;
        };
        match parse(o.def, e.value()) {
            Some(pick) => o.wanted = pick,
            None => tracing::warn!(
                "settings: {} line {}: `{}` is not a value of {} ({}), ignored",
                path.display(),
                e.line,
                e.value(),
                e.key,
                file::values(o.def)
            ),
        }
    }
    apply_ps5_preset_at_load(&mut opts);
    for o in &mut opts {
        o.running = o.wanted;
        if o.def.key == "frame_rate" {
            larp_gpu::frame::set_cap(o.written().map(|value| value as u32));
        }
        if o.def.target == Target::LegacyMul {
            larp_gpu::shader_cache::set_legacy_mul_data(o.written() == Some(1.0));
        } else if o.def.target != Target::Language || o.written().is_some() {
            ours(o.def.target, o.written());
        }
    }
    let set: Vec<String> = opts
        .iter()
        .filter(|o| o.wanted.is_some())
        .map(|o| format!("{}={}", o.def.key, o.text(o.wanted)))
        .collect();
    println!(
        "settings       {}: {}",
        path.display(),
        if set.is_empty() {
            "using defaults".to_owned()
        } else {
            format!(
                "{} of {} options set: {}",
                set.len(),
                opts.len(),
                set.join(", ")
            )
        }
    );
    for o in opts.iter().filter(|o| matches!(o.def.target, Target::OutputSize { .. })) {
        let given = match o.running {
            Some(value) => format!("{} from {}", value.text(o.def), path.display()),
            None => o.text(None),
        };
        println!("resolution     the title's output size this run: {given}");
    }
    *state() = Some(State {
        file,
        opts,
        startup: Some(startup::saved().to_vec()),
        menu: menu::Menu::default(),
        manager: None,
        live: false,
        applied: false,
    });
    larp_gpu::on_alt_enter(alt_enter_switched);
}

/// Alt+Enter switched the window, on the window's thread (`larp_gpu::on_alt_enter`).
fn alt_enter_switched(borderless: bool) {
    let mut guard = state();
    let Some(s) = guard.as_mut() else { return };
    let Some(option) = s.opts.iter_mut().find(|o| matches!(o.def.target, Target::Borderless)) else { return };
    let to = Some(Picked::Choice(usize::from(borderless)));
    if option.wanted == to {
        return;
    }
    option.wanted = to;
    option.running = to;
    let value = option.def.choices[usize::from(borderless)].text;
    if let Err(error) = save_setting(&mut s.file, option.def, value) {
        tracing::warn!(%error, "settings: could not save the window mode after Alt+Enter");
    }
    if menu_open() {
        menu::show(s);
    }
}

/// The title's settings manager is hooked: its apply always, its update's
/// condition if `live` (else every change waits for the next start).
pub fn hooked(manager: &'static SettingsManager, live: bool) {
    if let Some(s) = state().as_mut() {
        s.manager = Some(manager);
        s.live = live;
    }
    #[cfg(feature = "diagnostics")]
    if live {
        let _ = count::TABLE.set(manager);
        larp_gpu::on_report(count::report);
    }
}

/// Diagnostics: what the hooks of the manager's update and of its condition
/// saw since the last report, so a run's log says whether a change made in
/// the menu was given, held by a flag of the manager ([`asking`] gives
/// nothing while either is set), and committed by an update.
#[cfg(feature = "diagnostics")]
mod count {
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

    use larp_game::hooks::SettingsManager;

    /// The manager's offsets, read at every entry without the state's lock.
    pub(super) static TABLE: OnceLock<&'static SettingsManager> = OnceLock::new();
    /// Updates entered, and times the update's condition was asked.
    static CALLS: AtomicU64 = AtomicU64::new(0);
    static ASKED: AtomicU64 = AtomicU64::new(0);
    /// Of them, with the pending flag set and with the restart flag set at
    /// entry, whether or not a change of ours waited.
    static PENDING: AtomicU64 = AtomicU64::new(0);
    static RESTART: AtomicU64 = AtomicU64::new(0);
    /// Of them, with a change of ours waiting, and of those held by a flag.
    static WAITING: AtomicU64 = AtomicU64::new(0);
    static HELD: AtomicU64 = AtomicU64::new(0);
    /// Sets of ours given, and of those the title took as no change.
    static GIVEN: AtomicU64 = AtomicU64::new(0);
    static UNCHANGED: AtomicU64 = AtomicU64::new(0);

    /// At the update's entry.
    ///
    /// # Safety
    /// As [`super::updating`].
    pub(super) unsafe fn entered(manager: usize) {
        CALLS.fetch_add(1, Relaxed);
        let Some(m) = TABLE.get() else { return };
        // SAFETY: the manager's flag bytes (the caller; offsets of the table).
        let (pending, restart) = unsafe {
            (
                ((manager + m.pending_flag_at) as *const u8).read() != 0,
                ((manager + m.restart_flag_at) as *const u8).read() != 0,
            )
        };
        PENDING.fetch_add(u64::from(pending), Relaxed);
        RESTART.fetch_add(u64::from(restart), Relaxed);
    }

    pub(super) fn asked() {
        ASKED.fetch_add(1, Relaxed);
    }

    pub(super) fn waiting() {
        WAITING.fetch_add(1, Relaxed);
    }

    pub(super) fn held() {
        HELD.fetch_add(1, Relaxed);
    }

    pub(super) fn given(changed: bool) {
        GIVEN.fetch_add(1, Relaxed);
        UNCHANGED.fetch_add(u64::from(!changed), Relaxed);
    }

    /// The report's line: when the update ran or a change of ours waits.
    pub(super) fn report() {
        let take = |c: &AtomicU64| c.swap(0, Relaxed);
        let (calls, asked) = (take(&CALLS), take(&ASKED));
        let (pending, restart) = (take(&PENDING), take(&RESTART));
        let (waiting, held) = (take(&WAITING), take(&HELD));
        let (given, unchanged) = (take(&GIVEN), take(&UNCHANGED));
        let queued = super::QUEUED.load(Relaxed);
        if calls == 0 && given == 0 && !queued {
            return;
        }
        tracing::debug!(
            "settings manager's update since the last report: {calls} calls, at entry the pending flag set in \
             {pending} and the restart flag in {restart}; its condition asked {asked} times, {waiting} with a \
             change of ours waiting, {held} of them held by a flag; {given} sets given ({unchanged} taken as no \
             change); a change of ours waiting now: {}",
            if queued { "yes" } else { "no" }
        );
    }
}

/// Reads a field of a settings block.
///
/// # Safety
/// `block` must be a settings block of [`BLOCK_SIZE`] bytes.
unsafe fn read(block: *const u8, at: usize, kind: Kind) -> f64 {
    // SAFETY: inside the block, by the caller and the table.
    unsafe {
        let p = block.add(at);
        match kind {
            Kind::Bool => f64::from(p.read()),
            Kind::U32 => f64::from(p.cast::<u32>().read_unaligned()),
            Kind::I32 => f64::from(p.cast::<i32>().read_unaligned()),
            Kind::F32 => f64::from(p.cast::<f32>().read_unaligned()),
        }
    }
}

/// Writes a field of a settings block.
///
/// # Safety
/// As [`read`], and the block writable.
unsafe fn write(block: *mut u8, at: usize, kind: Kind, v: f64) {
    // SAFETY: inside the block, by the caller and the table.
    unsafe {
        let p = block.add(at);
        match kind {
            Kind::Bool => p.write(u8::from(v != 0.0)),
            Kind::U32 => p.cast::<u32>().write_unaligned(v as u32),
            Kind::I32 => p.cast::<i32>().write_unaligned(v as i32),
            Kind::F32 => p.cast::<f32>().write_unaligned(v as f32),
        }
    }
}

/// The value an option has in a settings block; `None` for one of the
/// layer's own options.
///
/// # Safety
/// As [`read`].
unsafe fn get(block: *const u8, target: Target) -> Option<f64> {
    // SAFETY: the caller's block; the offsets lie inside it (the table).
    unsafe {
        match target {
            Target::Field { at, kind } => Some(read(block, at, kind)),
            Target::OutputSize { width_at, height_at } => Some(size(
                read(block, width_at, Kind::U32) as u32,
                read(block, height_at, Kind::U32) as u32,
            )),
            Target::UpscalerScale
            | Target::Reflex
            | Target::AntiLag2
            | Target::Upscaler
            | Target::FsrVersion
            | Target::Sharpening
            | Target::Exposure
            | Target::DepthOfField
            | Target::Vignette
            | Target::HeatHaze
            | Target::WeatherFix
            | Target::UltimateEdition
            | Target::Borderless
            | Target::FrameGeneration
            | Target::FrameGenerator
            | Target::TextureDetail
            | Target::FirstPerson
            | Target::FirstPersonFov
            | Target::FirstPersonVehicleFov
            | Target::Hdr
            | Target::WorldSmith
            | Target::Kerosene
            | Target::LegacyMul
            | Target::DarnerMouse
            | Target::RightStickKey(_)
            | Target::Language
            | Target::Ps5Preset => None,
        }
    }
}

/// Puts an option's value into a settings block; nothing for one of the
/// layer's own options.
///
/// # Safety
/// As [`write`].
unsafe fn put(block: *mut u8, target: Target, v: f64) {
    // SAFETY: the caller's block; the offsets lie inside it (the table).
    unsafe {
        match target {
            Target::Field { at, kind } => write(block, at, kind, v),
            Target::OutputSize { width_at, height_at } => {
                let (w, h) = size_of(v);
                write(block, width_at, Kind::U32, f64::from(w));
                write(block, height_at, Kind::U32, f64::from(h));
                // When rendering below 4K (e.g. 2560x1440 or 1920x1080 on Series X), enable
                // the title's legacy 4K UI layout flag (+0x638) and size (+0x63C/+0x640) so
                // HUD/menus scale properly and match the patched UI memory pool (Issues #7, #14).
                if (w, h) != (3840, 2160) {
                    write(block, 0x638, Kind::Bool, 1.0);
                    write(block, 0x63C, Kind::U32, 3840.0);
                    write(block, 0x640, Kind::U32, 2160.0);
                }
            }
            Target::UpscalerScale
            | Target::Reflex
            | Target::AntiLag2
            | Target::Upscaler
            | Target::FsrVersion
            | Target::Sharpening
            | Target::Exposure
            | Target::DepthOfField
            | Target::Vignette
            | Target::HeatHaze
            | Target::WeatherFix
            | Target::UltimateEdition
            | Target::Borderless
            | Target::FrameGeneration
            | Target::FrameGenerator
            | Target::TextureDetail
            | Target::FirstPerson
            | Target::FirstPersonFov
            | Target::FirstPersonVehicleFov
            | Target::Hdr
            | Target::WorldSmith
            | Target::Kerosene
            | Target::LegacyMul
            | Target::DarnerMouse
            | Target::RightStickKey(_)
            | Target::Language
            | Target::Ps5Preset => {}
        }
    }
}

/// At the entry of `frame_settings_mgr_apply(manager, block, flag)`: our
/// values into `block`, which the title is about to make current; the
/// title's own values read from it first where ours are not in it.
///
/// # Safety
/// `block` must be the title's settings block, [`BLOCK_SIZE`] bytes,
/// writable, and not read by another thread meanwhile.
pub unsafe fn applying(block: *mut u8) {
    let mut guard = state();
    let Some(s) = guard.as_mut() else { return };
    let first = !s.applied;
    s.applied = true;
    let mut ours = Vec::new();
    for o in &mut s.opts {
        // SAFETY: the caller's block.
        let Some(was) = (unsafe { get(block, o.def.target) }) else {
            continue;
        };
        match o.written() {
            None => o.title = Some(was),
            Some(v) => {
                if first {
                    o.title = Some(was);
                }
                // SAFETY: as above, and writable (the caller).
                unsafe { put(block, o.def.target, v) };
                if first {
                    ours.push(format!(
                        "{} {} (the title's {})",
                        o.def.key,
                        o.number(v),
                        o.number(was)
                    ));
                }
            }
        }
    }
    if first {
        println!(
            "settings       the title's first settings apply: {}",
            if ours.is_empty() {
                "nothing of ours in it".to_owned()
            } else {
                format!("ours put in: {}", ours.join(", "))
            }
        );
    }
}

/// At the entry of `frame_settings_mgr_update(manager)`, in a diagnostics
/// build: counted.
///
/// # Safety
/// `manager` must be the title's settings manager.
#[cfg(feature = "diagnostics")]
pub unsafe fn updating(manager: usize) {
    // SAFETY: the caller's.
    unsafe { count::entered(manager) };
}

/// At the entry of `frame_settings_mgr_needs_update(manager)`: a change
/// waiting to take effect in this run goes to the manager's set in a copy
/// of its current block, unless the manager holds a pending or a
/// restart-pending block of its own (then at a later frame).
///
/// The place is the title's: the manager's update is a node of a job
/// graph the title begins every frame, and this function is the node's
/// condition. With the settings file idle and nothing pending it answers
/// no and the update is not entered, which is every frame of the world;
/// the update itself is no place to hand a change over. The condition is
/// asked every frame, after the frame before's run of the graph was waited
/// for and before this one's update can be queued, so the set races with
/// no update, and its answer then has the pending flag the set raised:
/// the update commits the change in the same frame. A change of the
/// restart list needs no update (`larp_game::settings::When::Reset`).
///
/// # Safety
/// `manager` must be the title's settings manager, at the entry of its
/// update's condition.
pub unsafe fn asking(manager: usize) {
    #[cfg(feature = "diagnostics")]
    count::asked();
    if !QUEUED.load(Ordering::Acquire) {
        return;
    }
    #[cfg(feature = "diagnostics")]
    count::waiting();
    let mut guard = state();
    let Some(s) = guard.as_mut() else { return };
    let Some(m) = s.manager else { return };
    // SAFETY: the manager's flag bytes (the caller; offsets of the table).
    let busy = unsafe {
        ((manager + m.pending_flag_at) as *const u8).read() != 0
            || ((manager + m.restart_flag_at) as *const u8).read() != 0
    };
    if busy {
        #[cfg(feature = "diagnostics")]
        count::held();
        return;
    }
    // Aligned as the title's own blocks; a copy the title only reads.
    let mut copy = vec![0u128; BLOCK_SIZE.div_ceil(16)];
    let block = copy.as_mut_ptr().cast::<u8>();
    // SAFETY: the manager's current block, BLOCK_SIZE bytes; written only
    // on this thread (by the apply).
    unsafe {
        std::ptr::copy_nonoverlapping((manager + m.current_at) as *const u8, block, BLOCK_SIZE)
    };
    let mut given = Vec::new();
    for o in &mut s.opts {
        let Some(pick) = o.queued.take() else {
            continue;
        };
        o.running = pick;
        if o.def.key == "frame_rate" {
            larp_gpu::frame::set_cap(o.written().map(|value| value as u32));
        }
        if o.def.target.in_block()
            && let Some(v) = o.written().or(o.title)
        {
            // SAFETY: our copy, BLOCK_SIZE bytes.
            unsafe { put(block, o.def.target, v) };
            given.push(format!("{}={}", o.def.key, o.number(v)));
        }
    }
    QUEUED.store(false, Ordering::Release);
    drop(guard);
    if given.is_empty() {
        return;
    }
    // SAFETY: the manager's vtable and its set slot (the table); the set
    // reads the copy (frame_settings_copy into its pending block) and does
    // not keep it.
    let changed = unsafe {
        let vtable = *(manager as *const usize);
        let set: extern "system" fn(usize, usize) -> u8 =
            std::mem::transmute(*((vtable + m.set_slot) as *const usize));
        set(manager, block as usize)
    };
    #[cfg(feature = "diagnostics")]
    count::given(changed & 1 != 0);
    println!(
        "settings       given at once to the title's settings manager ({}): {}{}",
        thread(),
        given.join(", "),
        if changed & 1 != 0 {
            ""
        } else {
            "; it took no change"
        }
    );
    drop(copy);
}

/// The calling thread, for the log.
fn thread() -> String {
    // SAFETY: a plain query.
    let id = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
    format!("thread {id}")
}
#[cfg(test)]
mod tests {
    use larp_game::settings::{BLOCK_SIZE, SETTINGS, Setting, Target, When, size};

    use super::{
        Opt, Pick, Picked, SettingsFile, State, applying, get, menu, parse, put, state,
    };


    /// The only test of this module that sets [`super::STATE`].
    #[test]
    fn applying_uses_packaged_defaults_for_taa_motion_blur_and_resolution() {
        let taa = SETTINGS
            .iter()
            .find(|s| s.key == "taa")
            .expect("setting exists");
        let values: Vec<f64> = taa.choices.iter().map(|c| c.value).collect();
        assert_eq!(values, [0.0, 1.0, 2.0]);
        // Non-zero title value (`1` or `2` depending on profile).
        const TITLE: f64 = 2.0;
        // The value after applying settings, and the title's value as read.
        let apply = |def: &'static Setting, pick: Pick, title_value| {
            *state() = Some(State {
                file: SettingsFile::read(std::env::temp_dir().join("larp-settings-block-test.ini")).unwrap(),
                startup: None,
                opts: vec![Opt {
                    def,
                    wanted: pick,
                    running: pick,
                    queued: None,
                    title: None,
                }],
                menu: menu::Menu::default(),
                manager: None,
                live: false,
                applied: false,
            });
            let mut copy = vec![0u128; BLOCK_SIZE.div_ceil(16)];
            let block = copy.as_mut_ptr().cast::<u8>();
            // SAFETY: our copy, BLOCK_SIZE bytes, on this thread only.
            let after = unsafe {
                put(block, def.target, title_value);
                applying(block);
                get(block, def.target)
            };
            let title = state().take().and_then(|s| s.opts[0].title);
            (after, title)
        };
        assert_eq!(apply(taa, None, TITLE), (Some(1.0), Some(TITLE)));
        assert_eq!(apply(taa, parse(taa, "default").unwrap(), TITLE), (Some(1.0), Some(TITLE)));
        for (i, c) in taa.choices.iter().enumerate() {
            assert_eq!(
                apply(taa, Some(Picked::Choice(i)), TITLE),
                (Some(c.value), Some(TITLE)),
                "taa {}",
                c.text
            );
        }
        let blur = SETTINGS.iter().find(|setting| setting.key == "motion_blur").unwrap();
        assert_eq!(apply(blur, parse(blur, "default").unwrap(), 1.0), (Some(0.0), Some(1.0)));
        assert_eq!(apply(blur, parse(blur, "on").unwrap(), 0.0), (Some(1.0), Some(0.0)));

        let resolution = SETTINGS.iter().find(|setting| setting.key == "resolution").unwrap();
        let title_size = size(3840, 2160);
        assert_eq!(
            apply(resolution, None, title_size),
            (Some(size(2560, 1440)), Some(title_size))
        );
        assert_eq!(
            apply(resolution, parse(resolution, "1920x1080").unwrap(), title_size),
            (Some(size(1920, 1080)), Some(title_size))
        );
    }

    #[test]
    fn graphics_defaults_match_the_presets_and_allow_overrides() {
        for (key, preset, override_value) in [
            ("borderless", "on", "off"),
            ("resolution", "2560x1440", "1920x1080"),
            ("upscaler", "fsr", "off"),
            ("upscaler_mode", "balanced", "quality"),
            ("upscaler_sharpening", "0.5", "off"),
            ("frame_generation", "2x", "off"),
            ("frame_generator", "xess", "fsr"),
        ] {
            let def = SETTINGS.iter().find(|setting| setting.key == key).unwrap();
            let mut opt = Opt { def, wanted: None, running: None, queued: None, title: None };
            let expected = parse(def, preset).flatten().unwrap().value(def);
            assert_eq!(opt.written(), Some(expected), "{key}");
            assert_eq!(opt.text(None), format!("default ({preset})"), "{key}");
            opt.running = parse(def, override_value).unwrap();
            assert_ne!(opt.written(), Some(expected), "{key}");
            opt.running = parse(def, "default").unwrap();
            assert_eq!(opt.written(), Some(expected), "{key}");
        }
    }

    #[test]
    fn retired_dlss_values_use_the_defaults_without_renumbering_other_choices() {
        for (key, active_choices) in [
            ("upscaler", &[("fsr", "2"), ("xess", "3")][..]),
            ("frame_generator", &[("fsr", "2"), ("mvfg", "3"), ("xess", "4")][..]),
        ] {
            let def = SETTINGS.iter().find(|setting| setting.key == key).unwrap();
            assert!(def.choices.iter().all(|choice| choice.value != 1.0));
            for value in ["dlss", "DLSS", "1", "1.0"] {
                assert!(matches!(parse(def, value), Some(None)), "{key}={value}");
            }
            for (name, number) in active_choices {
                let named = parse(def, name).flatten().unwrap();
                let numeric = parse(def, number).flatten().unwrap();
                assert_eq!(named.value(def), numeric.value(def), "{key}={name}");
            }
        }
    }

    #[test]
    fn switch_defaults_and_saved_overrides() {
        for (key, default, label, restart) in [
            ("vignette", Some(0.0), "off", false),
            ("motion_blur", Some(0.0), "off", false),
            ("depth_of_field", Some(0.0), "off", true),
            ("ultimate_edition", Some(1.0), "on", true),
            ("kerosene", None, "off", true),
        ] {
            let def = SETTINGS.iter().find(|s| s.key == key).unwrap();
            let on = parse(def, "on").unwrap();
            let off = parse(def, "off").unwrap();
            let mut opt = Opt {
                def,
                wanted: on,
                running: parse(def, "default").unwrap(),
                queued: None,
                title: None,
            };
            assert_eq!(matches!(opt.when(true), When::Start(_)), restart, "{key}");
            assert_eq!(opt.written(), default, "{key}");
            assert_eq!(opt.text(None), format!("default ({label})"), "{key}");
            opt.running = on;
            opt.wanted = off;
            assert_eq!(opt.written(), Some(1.0));
            opt.running = off;
            assert_eq!(opt.written(), Some(0.0));
        }
    }

    #[test]
    fn antilag2_preserves_default_and_explicit_values() {
        let s = SETTINGS.iter().find(|s| s.key == "antilag2").expect("the anti-lag option");
        let mut opt = Opt { def: s, wanted: None, running: None, queued: None, title: None };
        assert_eq!(parse(s, "default"), Some(None));
        assert_eq!(opt.written(), None);
        assert_eq!(opt.text(None), "default (auto)");
        assert_eq!(parse(s, "off"), Some(Some(Picked::Choice(0))));
        assert_eq!(parse(s, "on"), Some(Some(Picked::Choice(1))));
        assert_eq!(parse(s, "0"), Some(Some(Picked::Choice(0))));
        assert_eq!(parse(s, "1"), Some(Some(Picked::Choice(1))));
        assert_eq!(parse(s, "boost"), None);
        opt.running = parse(s, "on").unwrap();
        assert_eq!(opt.written(), Some(1.0));
        opt.running = parse(s, "off").unwrap();
        assert_eq!(opt.written(), Some(0.0));
    }

    #[test]
    fn fsr_version_parses_menu_and_numeric_choices() {
        let def = SETTINGS.iter().find(|setting| setting.target == Target::FsrVersion).unwrap();
        let mut opt = Opt { def, wanted: None, running: None, queued: None, title: None };
        assert_eq!(parse(def, "default"), Some(None));
        assert_eq!(opt.written(), None);
        assert_eq!(opt.text(None), "default (auto)");
        assert_eq!(parse(def, "fsr3"), Some(Some(Picked::Choice(0))));
        assert_eq!(parse(def, "3"), Some(Some(Picked::Choice(0))));
        assert_eq!(parse(def, "fsr4"), Some(Some(Picked::Choice(1))));
        assert_eq!(parse(def, "4"), Some(Some(Picked::Choice(1))));
        assert_eq!(parse(def, "cyboman"), Some(Some(Picked::Choice(2))));
        assert_eq!(parse(def, "cyboman_exact"), Some(Some(Picked::Choice(2))));
        assert_eq!(parse(def, "cyboman_lite_exact"), Some(Some(Picked::Choice(3))));
        assert_eq!(parse(def, "cyboman_lossy"), None);
        assert_eq!(parse(def, "cyboman_lite_lossy"), None);
        opt.running = parse(def, "cyboman_lite_exact").unwrap();
        assert_eq!(opt.written(), Some(6.0));
        assert!(matches!(opt.when(true), When::Reset | When::Start(_)));
    }

    #[test]
    fn settings_file_accepts_custom_fps_and_scale() {
        let frame_rate = SETTINGS.iter().find(|setting| setting.key == "frame_rate").unwrap();
        let scale = SETTINGS.iter().find(|setting| setting.target == Target::UpscalerScale).unwrap();
        assert_eq!(parse(frame_rate, "120"), Some(Some(Picked::Number(120.0))));
        assert_eq!(parse(frame_rate, "120.5"), None);
        assert_eq!(parse(scale, "0.75"), Some(Some(Picked::Number(0.75))));
        assert_eq!(parse(scale, "0.2"), None);
    }

    #[test]
    fn frame_rate_uses_the_package_default_when_unset_or_reset() {
        let def = SETTINGS.iter().find(|setting| setting.key == "frame_rate").unwrap();
        let mut option = Opt { def, wanted: None, running: None, queued: None, title: None };
        assert_eq!(option.written(), Some(60.0));
        option.running = parse(def, "40").unwrap();
        assert_eq!(option.written(), Some(40.0));
        option.running = parse(def, "default").unwrap();
        assert_eq!(option.written(), Some(60.0));
    }

    #[test]
    fn taa_defaults_to_one_unless_external_upscaling_bypasses_it() {
        assert_eq!(super::default_taa(false, false), 1.0);
        assert_eq!(super::default_taa(true, true), 1.0);
        assert_eq!(super::default_taa(true, false), 0.0);
    }

    #[test]
    fn heat_haze_uses_off_when_unset_or_reset() {
        let def = SETTINGS.iter().find(|setting| setting.target == Target::HeatHaze).unwrap();
        let mut option = Opt { def, wanted: None, running: None, queued: None, title: None };
        assert_eq!(option.written(), Some(0.0));
        assert_eq!(option.text(None), "default (off)");
        option.running = parse(def, "on").unwrap();
        assert_eq!(option.written(), Some(1.0));
        option.running = parse(def, "default").unwrap();
        assert_eq!(option.written(), Some(0.0));
    }

    #[test]
    fn ps5_preset_keys_exist_in_advanced_and_parse_to_choices() {
        use larp_game::settings::{PS5_PRESET_TITLE_KEYS, Page};

        assert_eq!(PS5_PRESET_TITLE_KEYS.len(), 13);
        for &(key, value) in PS5_PRESET_TITLE_KEYS {
            let def = SETTINGS
                .iter()
                .find(|s| s.key == key)
                .unwrap_or_else(|| panic!("missing PS5 preset key {key}"));
            assert_eq!(def.page, Page::Advanced, "{key}");
            assert!(matches!(def.when, When::Now | When::Reset), "{key}");
            assert!(
                matches!(parse(def, value), Some(Some(Picked::Choice(_)))),
                "{key}={value}"
            );
        }
        for excluded in [
            "directional_shadow_quality",
            "local_shadow_quality",
            "ped_max_texture_quality",
            "ped_prop_max_texture_quality",
            "shadow_soft_shadows",
            "upscaler",
            "upscaler_mode",
            "upscaler_sharpening",
            "frame_generation",
            "frame_generator",
        ] {
            assert!(
                !PS5_PRESET_TITLE_KEYS.iter().any(|&(k, _)| k == excluded),
                "{excluded} must not be modified by ps5_preset"
            );
        }
    }

    #[test]
    fn ps5_preset_at_load_applies_only_when_on_and_preserves_explicit_overrides() {
        use larp_game::settings::PS5_PRESET_TITLE_KEYS;

        let mut opts: Vec<Opt> = SETTINGS
            .iter()
            .map(|def| Opt {
                def,
                wanted: None,
                running: None,
                queued: None,
                title: None,
            })
            .collect();
        let preset_opt = opts.iter_mut().find(|o| o.def.target == Target::Ps5Preset).unwrap();
        preset_opt.wanted = parse(preset_opt.def, "on").unwrap();
        let msaa_opt = opts.iter_mut().find(|o| o.def.key == "map_msaa").unwrap();
        msaa_opt.wanted = parse(msaa_opt.def, "off").unwrap();

        super::apply_ps5_preset_at_load(&mut opts);

        for &(key, value) in PS5_PRESET_TITLE_KEYS {
            let opt = opts.iter().find(|o| o.def.key == key).unwrap();
            let expected = if key == "map_msaa" { "off" } else { value };
            assert_eq!(opt.wanted, parse(opt.def, expected).unwrap(), "{key}");
        }
        for untouched in [
            "directional_shadow_quality",
            "local_shadow_quality",
            "upscaler",
            "frame_generation",
            "upscaler_sharpening",
        ] {
            let opt = opts.iter().find(|o| o.def.key == untouched).unwrap();
            assert_eq!(opt.wanted, None, "{untouched}");
        }
    }
}
