//! The settings menu over the game: toggled with F10, driven by a pad's
//! d-pad or left stick, A and B and the shoulders, or by the keyboard's
//! arrows, Enter, Escape, Tab and the page keys (`crate::modules::gameinput`
//! gives the buttons held at each of its polls). The menu captures input while
//! open. On close, only buttons and keys still held are masked until release.
//! Drawn by `larp_gpu::overlay`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

static SWALLOW: AtomicBool = AtomicBool::new(false);
static TRIGGER_HELD: AtomicBool = AtomicBool::new(false);

use larp_game::settings::{Page, Target, When};
use larp_core::startup;
use larp_gpu::overlay::{self, Band, Panel, Row, Span, Tone};

use super::{Pick, Picked, QUEUED, State, file, reset_settings, save_setting, save_startup, state};
use super::text_edit::{TextEdit, TextOption};

/// The menu's actions, as bits of what is held.
pub const UP: u32 = 1;
pub const DOWN: u32 = 2;
pub const LEFT: u32 = 4;
pub const RIGHT: u32 = 8;
pub const CONFIRM: u32 = 0x10;
pub const BACK: u32 = 0x20;
pub const PREV_PAGE: u32 = 0x40;
pub const NEXT_PAGE: u32 = 0x80;
pub const TOGGLE: u32 = 0x100;
/// Not the menu's: F7 switches the `first_person` option, menu open or not.
pub const FIRST_PERSON: u32 = 0x200;

const SWALLOW_MAX: Duration = Duration::from_secs(2);

pub(crate) enum InputFilter {
    None,
    All,
    Held { buttons: [u32; PADS], keys: [u64; 4] },
}

use crate::modules::gameinput::PADS;

#[derive(Clone, Copy)]
struct ClosingInput {
    buttons: [u32; PADS],
    keys: [u64; 4],
}

impl ClosingInput {
    fn retain(self, current: Self) -> Option<Self> {
        let buttons = std::array::from_fn(|i| self.buttons[i] & current.buttons[i]);
        let keys = std::array::from_fn(|i| self.keys[i] & current.keys[i]);
        (buttons.iter().any(|&v| v != 0) || keys.iter().any(|&v| v != 0))
            .then_some(Self { buttons, keys })
    }
}

const DIRECTIONS: u32 = UP | DOWN | LEFT | RIGHT;
/// A direction held repeats after this, then this often.
const REPEAT_AFTER: Duration = Duration::from_millis(350);
const REPEAT_EVERY: Duration = Duration::from_millis(90);

const COLUMNS: u16 = 76;
/// Options shown at once; the list scrolls past them.
const VISIBLE: usize = 14;
const LABEL_AT: u16 = 2;
const VALUE_AT: u16 = 34;
const WHEN_AT: u16 = 60;
/// Rows of the selected option's description.
const ABOUT_ROWS: usize = 2;
/// Rows of when its change takes effect.
const EFFECT_ROWS: usize = 2;

#[derive(Default)]
pub(super) struct Menu {
    open: bool,
    page: usize,
    /// Per page: the option the cursor is on and the first one shown.
    cursor: [usize; Page::ALL.len()],
    top: [usize; Page::ALL.len()],
    /// While a value is being chosen: its index in the option's picks
    /// (0 the default).
    edit: Option<usize>,
    startup_group: Option<usize>,
    confirm_reset: bool,
    text: Option<TextEdit>,
    previous_keys: [u64; 4],
    /// What was held at the last poll.
    held: u32,
    /// The direction repeating and when it repeats next.
    repeat: Option<(u32, Instant)>,
    /// Input held at close, with an expiry for stuck buttons and keys.
    swallow: Option<(ClosingInput, Instant)>,
    /// A line for the next panel (a refused change).
    note: Option<String>,
}

#[derive(Clone, Copy)]
enum Item {
    Setting(usize),
    StartupGroup(usize),
    StartupOption(usize),
    CyclePerformanceOverlay,
    ResetSettings,
}

fn on_page(s: &State, page: Page) -> Vec<Item> {
    if page == Page::Startup {
        if s.startup.is_none() {
            return Vec::new();
        }
        return match s.menu.startup_group {
            Some(group) => startup::SETTINGS.iter().enumerate()
                .filter_map(|(i, opt)| (opt.group == group).then_some(Item::StartupOption(i)))
                .collect(),
            None => (0..startup::GROUPS.len()).map(Item::StartupGroup).collect(),
        };
    }
    let mut items: Vec<_> = s.opts
        .iter()
        .enumerate()
        .filter_map(|(i, opt)| {
            if opt.def.target == Target::Vignette && !crate::vignette::available() {
                return None;
            }
            (opt.def.page == page).then_some(Item::Setting(i))
        })
        .collect();
    if page == Page::General {
        items.push(Item::CyclePerformanceOverlay);
        items.push(Item::ResetSettings);
    }
    items
}

/// Where `pick` stands in an option's picks: the default first.
fn index(pick: Option<usize>) -> usize {
    pick.map_or(0, |i| i + 1)
}

fn pick(index: usize) -> Option<usize> {
    index.checked_sub(1)
}

/// Whether the menu is shown (mouse and keyboard lets the mouse go while it is).
pub fn is_open() -> bool {
    super::menu_open()
}

fn confirm_key(previous: [u64; 4], current: [u64; 4]) -> bool {
    const ENTER: u64 = 1 << 0x0D;
    const ALT: u64 = 1 << 0x12;
    const SIDE_ALT: u64 = (1 << (0xA4 % 64)) | (1 << (0xA5 % 64));
    current[0] & !previous[0] & ENTER != 0 && current[0] & ALT == 0 && current[2] & SIDE_ALT == 0
}

/// The menu's share of a poll of the input: `held`, the actions held now,
/// and the raw buttons and keys from this poll.
pub(crate) fn input(held: u32, buttons: [u32; PADS], keys: [u64; 4]) -> InputFilter {
    if !super::menu_open()
        && !SWALLOW.load(Ordering::Acquire)
        && (held & (TOGGLE | FIRST_PERSON)) == 0
        && !TRIGGER_HELD.load(Ordering::Acquire)
    {
        return InputFilter::None;
    }
    let current = ClosingInput { buttons, keys };
    let now = Instant::now();
    let mut guard = state();
    let Some(s) = guard.as_mut() else {
        return InputFilter::None;
    };
    let pressed = held & !s.menu.held;
    s.menu.held = held;
    let previous_keys = std::mem::replace(&mut s.menu.previous_keys, keys);
    TRIGGER_HELD.store((held & (TOGGLE | FIRST_PERSON)) != 0, Ordering::Release);
    if pressed & FIRST_PERSON != 0 && s.menu.text.is_none()
        && let Some(o) = s.opts.iter().position(|o| o.def.target == Target::FirstPerson)
    {
        // Its choices are off, on.
        change(s, o, Some(Picked::Choice(usize::from(!crate::firstperson::on()))));
        if s.menu.open {
            show(s);
        }
    }
    if pressed & TOGGLE != 0 {
        if s.menu.open {
            close(s, current, now);
        } else {
            s.menu.open = true;
            super::set_menu_open(true);
            s.menu.swallow = None;
            SWALLOW.store(false, Ordering::Release);
            show(s);
        }
        return InputFilter::All;
    }
    if !s.menu.open {
        if let Some((closing, until)) = s.menu.swallow
            && now < until
            && let Some(closing) = closing.retain(current)
        {
            s.menu.swallow = Some((closing, until));
            return InputFilter::Held { buttons: closing.buttons, keys: closing.keys };
        }
        s.menu.swallow = None;
        SWALLOW.store(false, Ordering::Release);
        return InputFilter::None;
    }
    let mut act = pressed;
    if confirm_key(previous_keys, keys) {
        act |= CONFIRM;
    }
    match s.menu.repeat {
        _ if pressed & DIRECTIONS != 0 => {
            let d = pressed & DIRECTIONS;
            s.menu.repeat = Some((d & d.wrapping_neg(), now + REPEAT_AFTER));
        }
        Some((d, _)) if held & d == 0 => s.menu.repeat = None,
        Some((d, at)) if now >= at => {
            act |= d;
            s.menu.repeat = Some((d, now + REPEAT_EVERY));
        }
        _ => {}
    }
    let typed = s.menu.text.as_mut().is_some_and(|text| text.keyboard(previous_keys, keys));
    if act != 0 {
        act_on(s, act, current, now);
    }
    if s.menu.open && (act != 0 || typed) {
        show(s);
    }
    InputFilter::All
}

fn close(s: &mut State, current: ClosingInput, now: Instant) {
    s.menu.open = false;
    super::set_menu_open(false);
    s.menu.edit = None;
    s.menu.text = None;
    s.menu.confirm_reset = false;
    s.menu.repeat = None;
    s.menu.note = None;
    s.menu.swallow = Some((current, now + SWALLOW_MAX));
    SWALLOW.store(true, Ordering::Release);
    overlay::hide();
}

fn act_on(s: &mut State, act: u32, current: ClosingInput, now: Instant) {
    let page = s.menu.page;
    let list = on_page(s, Page::ALL[page]);
    let at = s.menu.cursor[page].min(list.len().saturating_sub(1));
    s.menu.note = None;
    if s.menu.confirm_reset {
        if act & CONFIRM != 0 {
            s.menu.confirm_reset = false;
            s.menu.note = Some(match reset_settings(s) {
                Ok(()) => "Defaults saved. Restart to choose the game folder and console.".to_owned(),
                Err(error) => {
                    tracing::warn!(%error, "settings could not be reset");
                    larp_core::i18n::text("menu.note.save_failed").to_owned()
                }
            });
        } else if act & BACK != 0 {
            s.menu.confirm_reset = false;
        }
        return;
    }
    if let Some(text) = &mut s.menu.text {
        if act & CONFIRM != 0 {
            let option = text.option;
            let value = text.value.clone();
            let saved = match option {
                TextOption::Startup(i) => change_startup(s, i, &value),
                TextOption::Menu(i) => {
                    let value = if value.trim().is_empty() { "default" } else { value.trim() };
                    if let Some(rate) = super::parse(s.opts[i].def, value) {
                        change(s, i, rate)
                    } else {
                        let (min, max) = super::numeric_range(s.opts[i].def).expect("numeric editor");
                        s.menu.note = Some(format!("Enter a value from {min} to {max}, or clear it for Default."));
                        false
                    }
                }
            };
            if saved {
                s.menu.text = None;
            }
        } else if act & BACK != 0 {
            s.menu.text = None;
        } else if act & LEFT != 0 {
            text.value.pop();
        } else if act & RIGHT != 0 {
            text.append();
        } else if act & (UP | DOWN) != 0 {
            text.cycle(act & UP != 0);
        }
        return;
    }
    if let (Some(e), Some(&Item::Setting(o))) = (s.menu.edit, list.get(at)) {
        let definition = s.opts[o].def;
        let custom = definition.choices.len() + 1;
        let n = custom + usize::from(super::numeric_range(definition).is_some());
        if act & (UP | LEFT) != 0 {
            s.menu.edit = Some((e + n - 1) % n);
        } else if act & (DOWN | RIGHT) != 0 {
            s.menu.edit = Some((e + 1) % n);
        } else if act & CONFIRM != 0 {
            s.menu.edit = None;
            if e == custom {
                let value = s.opts[o].wanted.map(|choice| choice.value(definition).to_string()).unwrap_or_default();
                s.menu.text = Some(TextEdit::new(TextOption::Menu(o), value));
            } else {
                change(s, o, pick(e).map(Picked::Choice));
            }
        } else if act & BACK != 0 {
            s.menu.edit = None;
        }
        return;
    }
    if let (Some(e), Some(&Item::StartupOption(o))) = (s.menu.edit, list.get(at)) {
        let choices = startup::SETTINGS[o].input.choices().expect("choice editor");
        let n = choices.len() + 1;
        if act & (UP | LEFT) != 0 {
            s.menu.edit = Some((e + n - 1) % n);
        } else if act & (DOWN | RIGHT) != 0 {
            s.menu.edit = Some((e + 1) % n);
        } else if act & CONFIRM != 0 {
            let value = pick(e).map_or(startup::DEFAULT, |i| choices[i]);
            if change_startup(s, o, value) {
                s.menu.edit = None;
            }
        } else if act & BACK != 0 {
            s.menu.edit = None;
        }
        return;
    }
    if act & UP != 0 && !list.is_empty() {
        s.menu.cursor[page] = (at + list.len() - 1) % list.len();
    } else if act & DOWN != 0 && !list.is_empty() {
        s.menu.cursor[page] = (at + 1) % list.len();
    } else if act & (LEFT | PREV_PAGE) != 0 {
        s.menu.page = (page + Page::ALL.len() - 1) % Page::ALL.len();
    } else if act & (RIGHT | NEXT_PAGE) != 0 {
        s.menu.page = (page + 1) % Page::ALL.len();
    } else if act & CONFIRM != 0 && let Some(&item) = list.get(at) {
        match item {
            Item::CyclePerformanceOverlay => overlay::perf::toggle(),
            Item::ResetSettings => s.menu.confirm_reset = true,
            Item::StartupGroup(group) => {
                s.menu.startup_group = Some(group);
                s.menu.cursor[page] = 0;
                s.menu.top[page] = 0;
            }
            Item::StartupOption(i) => {
                let def = &startup::SETTINGS[i];
                let saved = startup_value(s, i);
                if let Some(choices) = def.input.choices() {
                    let value = def.input.value(saved).ok().flatten();
                    s.menu.edit = Some(index(choices.iter().position(|choice| Some(*choice) == value)));
                } else {
                    let text = def.input.value(saved).unwrap_or(Some(saved)).unwrap_or_default();
                    s.menu.text = Some(TextEdit::new(TextOption::Startup(i), text.to_owned()));
                }
            }
            Item::Setting(o) => {
                let opt = &s.opts[o];
                if opt.def.target == Target::Borderless {
                    let on = opt.wanted.map_or_else(larp_gpu::borderless_now, |pick| {
                        pick.value(opt.def) == 1.0
                    });
                    change(s, o, Some(Picked::Choice(usize::from(!on))));
                } else if opt.def.target == Target::Ps5Preset {
                    let on = opt.wanted.is_some_and(|pick| pick.value(opt.def) == 1.0);
                    if !super::toggle_ps5_preset(s, o, !on) {
                        s.menu.note = Some(larp_core::i18n::text("menu.note.save_failed").to_owned());
                    }
                } else if opt.def.key == "frame_rate" || matches!(opt.wanted, Some(Picked::Number(_))) {
                    let value = opt.wanted.map(|value| value.text(opt.def)).unwrap_or_default();
                    s.menu.text = Some(TextEdit::new(TextOption::Menu(o), value));
                } else {
                    s.menu.edit = Some(index(opt.wanted.and_then(|choice| match choice {
                        Picked::Choice(i) => Some(i),
                        Picked::Number(_) => None,
                    })));
                }
            }
        }
    } else if act & BACK != 0 {
        if Page::ALL[page] == Page::Startup && let Some(group) = s.menu.startup_group.take() {
            s.menu.cursor[page] = group;
            s.menu.top[page] = 0;
        } else {
            close(s, current, now);
            return;
        }
    }
    // The cursor's row stays in view.
    let page = s.menu.page;
    let at = s.menu.cursor[page];
    let top = &mut s.menu.top[page];
    if at < *top {
        *top = at;
    } else if at >= *top + VISIBLE {
        *top = at + 1 - VISIBLE;
    }
}

fn startup_value(s: &State, setting: usize) -> &str {
    s.startup.as_ref().and_then(|values| values[setting].as_deref()).unwrap_or(startup::DEFAULT)
}

fn change_startup(s: &mut State, option: usize, value: &str) -> bool {
    let def = &startup::SETTINGS[option];
    let value = match def.input.value(value) {
        Ok(Some(value)) => value,
        Ok(None) if def.key == "game_dir" => "",
        Ok(None) => startup::DEFAULT,
        Err(reason) => {
            s.menu.note = Some(reason.to_owned());
            return false;
        }
    };
    if let Err(error) = save_startup(&mut s.file, def, value) {
        tracing::warn!(%error, setting = %def.key, "startup setting could not be saved");
        s.menu.note = Some(larp_core::i18n::text("menu.note.save_failed").to_owned());
        return false;
    }
    if let Some(values) = &mut s.startup {
        values[option] = Some(value.to_owned());
    }
    s.menu.note = Some("Saved. Restart Larp to apply this change.".to_owned());
    true
}

/// The file's value of option `o` becomes `to`: written to the file at
/// once, and given to the title at once or at the next start.
fn change(s: &mut State, o: usize, to: Pick) -> bool {
    let opt = &mut s.opts[o];
    if opt.wanted == to {
        return true;
    }
    let (was, def) = (opt.text(opt.wanted), opt.def);
    let text = to.map_or_else(|| "default".to_owned(), |value| value.text(def));
    if let Err(e) = save_setting(&mut s.file, def, &text) {
        tracing::warn!("settings: {} could not be written ({e})", s.file.path().display());
        s.menu.note = Some(larp_core::i18n::text("menu.note.save_failed").to_owned());
        return false;
    }
    opt.wanted = to;
    let when = match opt.when(s.live) {
        w @ (When::Now | When::Reset) if !def.target.in_block() => {
            opt.running = to;
            super::ours(def.target, opt.written());
            if w == When::Now { "at once, by the layer" } else { "at the title's frame reset, which the layer asks for" }
                .to_owned()
        }
        w @ (When::Now | When::Reset) => {
            opt.queued = Some(to);
            QUEUED.store(true, std::sync::atomic::Ordering::Release);
            if w == When::Now { "at once" } else { "at once, by the title's frame reset" }.to_owned()
        }
        When::Start(why) => format!("at the next start ({why})"),
    };
    println!(
        "settings       menu: {} {} -> {}, {when}; written to {}",
        def.key,
        was,
        opt.text(to),
        s.file.path().display(),
    );
    true
}

/// Words / characters of `text` in lines of at most `width` display columns.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    let mut col = 0usize;
    let mut is_first_word = true;
    for word in text.split_whitespace() {
        let word_w = larp_core::i18n::display_width(word);
        let need_space = usize::from(!is_first_word && col > 0);
        if col > 0 && col + need_space + word_w <= width {
            let line = lines.last_mut().expect("one line at least");
            if need_space > 0 {
                line.push(' ');
                col += 1;
            }
            line.push_str(word);
            col += word_w;
        } else if word_w <= width {
            if col > 0 {
                lines.push(String::new());
            }
            let line = lines.last_mut().expect("one line at least");
            line.push_str(word);
            col = word_w;
        } else {
            // Long CJK run or unspaced token: break on char boundaries by display width.
            if col > 0 && need_space > 0 {
                let first_cw = word.chars().next().map_or(1, larp_core::i18n::char_width);
                if col + 1 + first_cw <= width {
                    lines.last_mut().expect("one line at least").push(' ');
                    col += 1;
                } else {
                    lines.push(String::new());
                    col = 0;
                }
            }
            for ch in word.chars() {
                let cw = larp_core::i18n::char_width(ch);
                if col > 0 && col + cw > width {
                    lines.push(String::new());
                    col = 0;
                }
                lines.last_mut().expect("one line at least").push(ch);
                col += cw;
            }
        }
        is_first_word = false;
    }
    lines
}

fn span(column: u16, text: impl Into<String>, tone: Tone) -> Span {
    Span {
        column,
        text: text.into(),
        tone,
    }
}

fn row(band: Band, spans: Vec<Span>) -> Row {
    Row { band, spans }
}

fn rule() -> Row {
    row(Band::Rule, Vec::new())
}

fn when_text(when: When) -> (&'static str, Tone) {
    match when {
        When::Now => (larp_core::i18n::text("menu.when.now"), Tone::Now),
        When::Reset => (larp_core::i18n::text("menu.when.reset"), Tone::Now),
        When::Start(_) => (larp_core::i18n::text("menu.when.start"), Tone::Later),
    }
}

fn setting_label(def: &larp_game::settings::Setting) -> &str {
    let key = format!("setting.{}.label", def.key);
    larp_core::i18n::lookup(&key).unwrap_or(def.label)
}

fn setting_about(def: &larp_game::settings::Setting) -> &str {
    let key = format!("setting.{}.about", def.key);
    larp_core::i18n::lookup(&key).unwrap_or(def.about)
}

fn page_name(page: Page) -> &'static str {
    larp_core::i18n::text(match page {
        Page::General => "menu.page.general",
        Page::Graphics => "menu.page.graphics",
        Page::Gameplay => "menu.page.gameplay",
        Page::Controls => "menu.page.controls",
        Page::Advanced => "menu.page.advanced",
        Page::Startup => return "Startup",
    })
}

fn typed_value(text: &TextEdit) -> String {
    let mut width = 0;
    let tail: Vec<char> = text.value.chars().rev().take_while(|&ch| {
        width += larp_core::i18n::char_width(ch);
        width <= usize::from(WHEN_AT - VALUE_AT - 2)
    }).collect();
    format!("{}_", tail.into_iter().rev().collect::<String>())
}

/// The panel for the menu as it stands, shown from the next present.
pub(super) fn show(s: &State) {
    let page = s.menu.page;
    let list = on_page(s, Page::ALL[page]);
    let at = s.menu.cursor[page].min(list.len().saturating_sub(1));
    let top = s.menu.top[page];
    let mut rows = Vec::new();
    rows.push(row(
        Band::Title,
        vec![span(1, larp_core::i18n::text("menu.title"), Tone::Heading)],
    ));
    let page_names = Page::ALL.map(page_name);
    let tabs_width: u16 = page_names
        .iter()
        .map(|name| larp_core::i18n::display_width(name) as u16 + 3)
        .sum();
    let mut tabs = Vec::with_capacity(Page::ALL.len());
    let mut column = COLUMNS.saturating_sub(tabs_width) / 2;
    for (i, name) in page_names.iter().enumerate() {
        let tone = if i == page { Tone::Value } else { Tone::Dim };
        let text = if i == page {
            format!("[{name}]")
        } else {
            format!(" {name} ")
        };
        let width = larp_core::i18n::display_width(&text) as u16 + 1;
        tabs.push(span(column, text, tone));
        column += width;
    }
    rows.push(row(Band::Plain, tabs));
    let about_page = match Page::ALL[page] {
        Page::Advanced => larp_core::i18n::text("menu.page_about.advanced"),
        Page::Startup => s.menu.startup_group.map_or("Settings applied when Larp starts", |group| startup::GROUPS[group]),
        _ => "",
    };
    rows.push(row(
        Band::Plain,
        vec![
            span(1, about_page, Tone::Dim),
            span(WHEN_AT + 6, format!("{}/{}", if list.is_empty() { 0 } else { at + 1 }, list.len()), Tone::Dim),
        ],
    ));
    rows.push(rule());
    for slot in 0..VISIBLE {
        let Some(&item) = list.get(top + slot) else {
            rows.push(row(Band::Plain, Vec::new()));
            continue;
        };
        let selected = top + slot == at;
        let label_tone = if selected { Tone::Heading } else { Tone::Text };
        let band = if selected { Band::Selected } else { Band::Plain };
        let o = match item {
            Item::Setting(o) => o,
            Item::CyclePerformanceOverlay => {
                rows.push(row(band, vec![
                    span(LABEL_AT, larp_core::i18n::text("menu.action.perf.label"), label_tone),
                    span(VALUE_AT, larp_core::i18n::text("menu.action.perf.cycle"), Tone::Value),
                ]));
                continue;
            }
            Item::ResetSettings => {
                rows.push(row(band, vec![
                    span(LABEL_AT, "Reset settings to defaults", label_tone),
                    span(VALUE_AT, if s.menu.confirm_reset { "Confirm reset" } else { "Reset" }, Tone::Later),
                ]));
                continue;
            }
            Item::StartupGroup(group) => {
                rows.push(row(band, vec![span(LABEL_AT, startup::GROUPS[group], label_tone)]));
                continue;
            }
            Item::StartupOption(option) => {
                let def = &startup::SETTINGS[option];
                let default = def.default.map_or_else(|| "Default".to_owned(), |value| format!("Default ({value})"));
                let value = if let Some(text) = s.menu.text.as_ref().filter(|_| selected) {
                    typed_value(text)
                } else if let Some(edit) = s.menu.edit.filter(|_| selected) {
                    let choices = def.input.choices().expect("choice editor");
                    format!("< {} >", pick(edit).map_or(default.as_str(), |i| choices[i]))
                } else {
                    let saved = startup_value(s, option);
                    let display = match def.input.value(saved) {
                        Ok(Some(value)) => value,
                        Ok(None) => &default,
                        Err(_) => saved,
                    };
                    wrap(display, (WHEN_AT - VALUE_AT - 1) as usize).into_iter().next().unwrap_or_default()
                };
                let label = wrap(def.label, (VALUE_AT - LABEL_AT - 1) as usize).into_iter().next().unwrap_or_default();
                rows.push(row(band, vec![
                    span(LABEL_AT, label, label_tone),
                    span(VALUE_AT, value, Tone::Value),
                    span(WHEN_AT, larp_core::i18n::text("menu.when.start"), Tone::Later),
                ]));
                continue;
            }
        };
        let opt = &s.opts[o];
        let mut spans = vec![span(LABEL_AT, setting_label(opt.def), label_tone)];
        let value = if let Some(text) = s.menu.text.as_ref().filter(|_| selected) {
            typed_value(text)
        } else if let Some(edit) = s.menu.edit.filter(|_| selected) {
            if edit > opt.def.choices.len() {
                "< Custom >".to_owned()
            } else {
                format!("< {} >", opt.display_text(pick(edit).map(Picked::Choice)))
            }
        } else {
            opt.display_text(opt.wanted)
        };
        spans.push(span(VALUE_AT, value, Tone::Value));
        let (w, t) = when_text(opt.when(s.live));
        spans.push(span(WHEN_AT, w, t));
        rows.push(row(band, spans));
    }
    rows.push(rule());
    let selected = match list.get(at) {
        Some(Item::Setting(o)) => Some(&s.opts[*o]),
        _ => None,
    };
    let about = match list.get(at) {
        Some(Item::CyclePerformanceOverlay) => larp_core::i18n::text("menu.action.perf.about"),
        Some(Item::ResetSettings) => "Resets game folder, console mode, bindings, and all options. Saves and caches stay on disk.",
        Some(Item::StartupOption(i)) => startup::SETTINGS[*i].about,
        Some(Item::StartupGroup(_)) => "Open this category to see its settings and what each option does.",
        _ => selected.map_or("", |o| setting_about(o.def)),
    };
    let mut about = wrap(about, (COLUMNS - 2) as usize);
    about.resize(ABOUT_ROWS, String::new());
    for line in about.into_iter().take(ABOUT_ROWS) {
        rows.push(row(Band::Plain, vec![span(1, line, Tone::Text)]));
    }
    let (effect, effect_tone, state_line) = match selected {
        Some(o) => {
                let when = o.when(s.live);
                let tone = if matches!(when, When::Now | When::Reset) {
                    Tone::Now
                } else {
                    Tone::Later
                };
                let running = if o.wanted != o.running && !matches!(when, When::Now | When::Reset) {
                    larp_core::i18n::format("menu.status.this_run", &[&o.display_text(o.running)])
                } else {
                    super::ours_status(o.def.target)
                };
                (file::when_localized(when), tone, running)
        },
        None => match list.get(at) {
            Some(Item::StartupOption(i)) => {
                let def = &startup::SETTINGS[*i];
                (format!("[{}] {}", def.section, def.key), Tone::Later, String::new())
            }
            _ => (String::new(), Tone::Dim, String::new()),
        },
    };
    let mut effect = wrap(&effect, (COLUMNS - 2) as usize);
    effect.resize(EFFECT_ROWS, String::new());
    for line in effect.into_iter().take(EFFECT_ROWS) {
        rows.push(row(Band::Plain, vec![span(1, line, effect_tone)]));
    }
    let line = s.menu.note.clone().unwrap_or(state_line);
    rows.push(row(Band::Plain, vec![span(1, line, Tone::Later)]));
    if s.manager.is_none()
        && selected.is_some_and(|o| o.def.target.in_block() || o.def.target == Target::Ps5Preset)
    {
        let last = rows.len() - 1;
        rows[last] = row(
            Band::Plain,
            vec![span(
                1,
                larp_core::i18n::text("menu.status.no_hooks"),
                Tone::Fixed,
            )],
        );
    }
    rows.push(rule());
    let hints = if s.menu.confirm_reset {
        "Enter / A resets all settings   Esc / B cancels".to_owned()
    } else if let Some(text) = &s.menu.text {
        format!("Type or use Up/Down [{}]   Right adds   Left erases   A saves   B cancels", text.character())
    } else if s.menu.edit.is_some() {
        larp_core::i18n::text("menu.hints.edit").to_owned()
    } else {
        larp_core::i18n::text("menu.hints.browse").to_owned()
    };
    rows.push(row(Band::Plain, vec![span(1, hints, Tone::Dim)]));
    overlay::show(Panel {
        columns: COLUMNS,
        rows,
    });
}

#[cfg(test)]
mod tests {
    use super::super::{Ini, Opt, SettingsFile, parse};
    use super::*;

    #[test]
    fn alt_enter_does_not_confirm_menu_actions() {
        let enter = [1 << 0x0D, 0, 0, 0];
        assert!(confirm_key([0; 4], enter));
        for alt in [0x12, 0xA4, 0xA5] {
            let mut chord = enter;
            chord[alt / 64] |= 1 << (alt % 64);
            assert!(!confirm_key([0; 4], chord));
            assert!(!confirm_key(chord, enter));
        }
    }

    #[test]
    fn confirm_toggles_fullscreen_from_general() {
        let path = std::env::temp_dir().join(format!("larp-fullscreen-{}.ini", std::process::id()));
        std::fs::write(&path, "[picture]\nborderless = off\n").unwrap();
        let def = larp_game::settings::SETTINGS
            .iter()
            .find(|def| def.target == Target::Borderless)
            .unwrap();
        let off = parse(def, "off").unwrap();
        let on = parse(def, "on").unwrap();
        let mut s = State {
            file: SettingsFile::read(path).unwrap(),
            startup: None,
            opts: vec![Opt {
                def,
                wanted: off,
                running: off,
                queued: None,
                title: None,
            }],
            menu: Menu::default(),
            manager: None,
            live: false,
            applied: false,
        };
        let current = ClosingInput { buttons: [0; PADS], keys: [0; 4] };
        act_on(&mut s, CONFIRM, current, Instant::now());
        assert!(s.menu.edit.is_none());
        assert_eq!(s.opts[0].running, on);
        assert_eq!(s.file.document().text(), "[picture]\nborderless = on\n");

        act_on(&mut s, CONFIRM, current, Instant::now());
        assert_eq!(s.opts[0].running, off);
        assert_eq!(s.file.document().text(), "[picture]\nborderless = off\n");
        std::fs::remove_file(s.file.path()).unwrap();
    }

    #[test]
    fn legacy_multiply_change_is_saved_for_next_start() {
        let path = std::env::temp_dir().join(format!("larp-settings-{}.ini", std::process::id()));
        let existing = "[picture]\nfirst_person = on\n\n[untested]\nlighting_quality = high\n";
        std::fs::write(&path, existing).unwrap();
        let def = larp_game::settings::SETTINGS
            .iter()
            .find(|def| def.target == Target::LegacyMul)
            .unwrap();
        let page = Page::ALL.iter().position(|&page| page == def.page).unwrap();
        let mut s = State {
            file: SettingsFile::read(path).unwrap(),
            startup: None,
            opts: vec![Opt {
                def,
                wanted: None,
                running: None,
                queued: None,
                title: None,
            }],
            menu: Menu { page, ..Menu::default() },
            manager: None,
            live: false,
            applied: false,
        };
        let existing = format!("{existing}\n[launch]\ngame_dir = A:\\Game\n\n[keyboard_mouse]\nlegacy_mul = W\n");
        std::fs::write(s.file.path(), &existing).unwrap();
        let now = Instant::now();
        for action in [CONFIRM, DOWN, CONFIRM] {
            let current = ClosingInput { buttons: [0; PADS], keys: [0; 4] };
            act_on(&mut s, action, current, now);
        }
        let written = std::fs::read_to_string(s.file.path());
        std::fs::remove_file(s.file.path()).unwrap();
        assert_eq!(written.unwrap(), format!("{existing}\n[graphics]\nlegacy_mul = exact\n"));
        assert_eq!(s.opts[0].wanted, parse(def, "exact").unwrap());
        assert_eq!(s.opts[0].text(None), "default (data)");
        assert_eq!(s.opts[0].written(), Some(1.0));
    }

    #[test]
    fn startup_editor_validates_and_saves_preload_workers() {
        let path = std::env::temp_dir().join(format!("larp-startup-{}.ini", std::process::id()));
        let existing = "[launch]\nframe_rate = 60\n\n[graphics]\nframe_rate = 40\n";
        std::fs::write(&path, existing).unwrap();
        let mut s = State {
            file: SettingsFile::read(path).unwrap(),
            opts: Vec::new(),
            startup: Some(startup::read_settings(&Ini::parse(existing))),
            menu: Menu { page: Page::ALL.iter().position(|&page| page == Page::Startup).unwrap(), ..Menu::default() },
            manager: None,
            live: false,
            applied: false,
        };
        let setting = startup::SETTINGS.iter().position(|opt| opt.key == "preload_threads").unwrap();
        let current = ClosingInput { buttons: [0; PADS], keys: [0; 4] };
        let now = Instant::now();
        s.menu.cursor[s.menu.page] = startup::SETTINGS[setting].group;
        act_on(&mut s, CONFIRM, current, now);
        assert_eq!(s.menu.startup_group, Some(startup::SETTINGS[setting].group));
        s.menu.cursor[s.menu.page] = on_page(&s, Page::Startup).iter()
            .position(|item| matches!(item, Item::StartupOption(i) if *i == setting)).unwrap();
        act_on(&mut s, CONFIRM, current, now);
        s.menu.text.as_mut().unwrap().value = "99".to_owned();
        act_on(&mut s, CONFIRM, current, now);
        assert!(s.menu.text.is_some());
        assert_eq!(std::fs::read_to_string(s.file.path()).unwrap(), existing);
        s.menu.text.as_mut().unwrap().value = "max".to_owned();
        act_on(&mut s, CONFIRM, current, now);
        assert!(s.menu.text.is_none());
        let written = std::fs::read_to_string(s.file.path());
        std::fs::remove_file(s.file.path()).unwrap();
        assert_eq!(written.unwrap(), format!("{existing}\n[startup]\npreload_threads = max\n"));
    }

    #[test]
    fn reset_requires_confirmation_and_clears_the_whole_ini() {
        let path = std::env::temp_dir().join(format!("larp-reset-{}.ini", std::process::id()));
        let configured = "[launch]\nconsole = series-s\ngame_dir = A:\\Game\n\n[startup]\npreload_threads = max\n\n[darner_bindings]\nA = Space\n";
        std::fs::write(&path, configured).unwrap();
        let mut s = State {
            file: SettingsFile::read(path).unwrap(),
            opts: Vec::new(),
            startup: Some(startup::read_settings(&Ini::parse(configured))),
            menu: Menu::default(),
            manager: None,
            live: false,
            applied: false,
        };
        s.menu.cursor[0] = on_page(&s, Page::General)
            .iter()
            .position(|item| matches!(item, Item::ResetSettings))
            .unwrap();
        let current = ClosingInput { buttons: [0; PADS], keys: [0; 4] };
        let now = Instant::now();
        act_on(&mut s, CONFIRM, current, now);
        assert!(s.menu.confirm_reset);
        assert_eq!(std::fs::read_to_string(s.file.path()).unwrap(), configured);
        act_on(&mut s, BACK, current, now);
        assert!(!s.menu.confirm_reset);
        assert_eq!(std::fs::read_to_string(s.file.path()).unwrap(), configured);
        act_on(&mut s, CONFIRM, current, now);
        act_on(&mut s, CONFIRM, current, now);
        let saved = std::fs::read_to_string(s.file.path());
        std::fs::remove_file(s.file.path()).unwrap();
        assert_eq!(saved.unwrap(), file::default_text());
        assert!(s.startup.as_ref().unwrap().iter().all(Option::is_none));
    }

    #[test]
    fn confirm_toggles_ps5_preset_and_restores_title_values() {
        use larp_game::settings::{PS5_PRESET_TITLE_KEYS, SETTINGS};

        let path = std::env::temp_dir().join(format!("larp-ps5-preset-{}.ini", std::process::id()));
        let initial = "[graphics]\nupscaler = fsr\nframe_generation = 2x\nupscaler_sharpening = 0.5\n\n[untested]\ndirectional_shadow_quality = high\n";
        std::fs::write(&path, initial).unwrap();
        let file = SettingsFile::read(path).unwrap();
        let mut opts: Vec<Opt> = SETTINGS
            .iter()
            .map(|def| {
                let mut wanted = None;
                for entry in file.document().entries() {
                    if def.key.eq_ignore_ascii_case(entry.key) {
                        wanted = parse(def, entry.value()).unwrap();
                    }
                }
                let title = def.target.in_block().then_some(0.0);
                Opt {
                    def,
                    wanted,
                    running: wanted,
                    queued: None,
                    title,
                }
            })
            .collect();
        // Give a few representative preset keys non-zero title defaults to verify restoration.
        for (key, title_val) in [
            ("global_illumination_quality", 1.0),
            ("reflection_quality", 0.0),
            ("directional_screen_space_shadow_quality", 0.0),
            ("map_msaa", 0.0),
        ] {
            opts.iter_mut().find(|o| o.def.key == key).unwrap().title = Some(title_val);
        }
        let page = Page::ALL.iter().position(|&p| p == Page::Advanced).unwrap();
        let mut s = State {
            file,
            startup: None,
            opts,
            menu: Menu { page, ..Menu::default() },
            manager: None,
            live: true,
            applied: true,
        };
        let preset_pos = on_page(&s, Page::Advanced)
            .iter()
            .position(|item| matches!(item, Item::Setting(i) if s.opts[*i].def.target == Target::Ps5Preset))
            .unwrap();
        assert_eq!(preset_pos, 0);
        s.menu.cursor[page] = preset_pos;
        let current = ClosingInput { buttons: [0; PADS], keys: [0; 4] };
        let now = Instant::now();

        // Toggle ON.
        act_on(&mut s, CONFIRM, current, now);
        let preset_opt = s.opts.iter().find(|o| o.def.target == Target::Ps5Preset).unwrap();
        assert_eq!(preset_opt.wanted, parse(preset_opt.def, "on").unwrap());
        assert_eq!(preset_opt.running, parse(preset_opt.def, "on").unwrap());

        for &(key, value) in PS5_PRESET_TITLE_KEYS {
            let opt = s.opts.iter().find(|o| o.def.key == key).unwrap();
            let expected = parse(opt.def, value).unwrap();
            assert_eq!(opt.wanted, expected, "{key} wanted on");
            assert_eq!(opt.queued, Some(expected), "{key} queued on");
        }
        // Lowered key and layer upscaling/FG/sharpening settings must remain untouched.
        let dir_shadow = s.opts.iter().find(|o| o.def.key == "directional_shadow_quality").unwrap();
        assert_eq!(dir_shadow.wanted, parse(dir_shadow.def, "high").unwrap());
        assert_eq!(dir_shadow.queued, None);
        let upscaler = s.opts.iter().find(|o| o.def.key == "upscaler").unwrap();
        assert_eq!(upscaler.wanted, parse(upscaler.def, "fsr").unwrap());
        let fg = s.opts.iter().find(|o| o.def.key == "frame_generation").unwrap();
        assert_eq!(fg.wanted, parse(fg.def, "2x").unwrap());
        let sharp = s.opts.iter().find(|o| o.def.key == "upscaler_sharpening").unwrap();
        assert_eq!(sharp.wanted, parse(sharp.def, "0.5").unwrap());

        // Simulate `asking()` applying queued values.
        for opt in &mut s.opts {
            if let Some(pick) = opt.queued.take() {
                opt.running = pick;
            }
        }
        let gi = s.opts.iter().find(|o| o.def.key == "global_illumination_quality").unwrap();
        assert_eq!(gi.written().or(gi.title), Some(2.0));

        // Toggle OFF: all 13 keys return to `default` / title's own values.
        act_on(&mut s, CONFIRM, current, now);
        let preset_opt = s.opts.iter().find(|o| o.def.target == Target::Ps5Preset).unwrap();
        assert_eq!(preset_opt.wanted, parse(preset_opt.def, "off").unwrap());
        for &(key, _) in PS5_PRESET_TITLE_KEYS {
            let opt = s.opts.iter().find(|o| o.def.key == key).unwrap();
            assert_eq!(opt.wanted, None, "{key} wanted off");
            assert_eq!(opt.queued, Some(None), "{key} queued off");
        }
        for opt in &mut s.opts {
            if let Some(pick) = opt.queued.take() {
                opt.running = pick;
            }
        }
        let gi = s.opts.iter().find(|o| o.def.key == "global_illumination_quality").unwrap();
        assert_eq!(gi.written().or(gi.title), Some(1.0));
        let refl = s.opts.iter().find(|o| o.def.key == "reflection_quality").unwrap();
        assert_eq!(refl.written().or(refl.title), Some(0.0));

        let saved = std::fs::read_to_string(s.file.path()).unwrap();
        std::fs::remove_file(s.file.path()).unwrap();
        assert!(saved.contains("ps5_preset = off"));
        assert!(saved.contains("global_illumination_quality = default"));
        assert!(saved.contains("directional_shadow_quality = high"));
        assert!(saved.contains("upscaler = fsr"));
    }
}
