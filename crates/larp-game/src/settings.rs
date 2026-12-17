//! The title and layer settings offered to the player (the
//! settings file and the menu over the game, `larp_hle::settings`):
//! where each lies in the title's settings block, its type, the values
//! offered, and when a change reaches the picture.
//!
//! The block (0x6F8 bytes) is the one `frame_settings_mgr_apply` takes
//! and makes current: a profile part at +0x10 and the system part at
//! +0x450, whose graphics part is at +0x460, its advanced graphics part
//! at +0x4E0 and its video part at +0x628. Offsets here are of the
//! block, as read in the title's code.

/// The size of a settings block.
pub const BLOCK_SIZE: usize = 0x6F8;

/// How a field is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// One byte, 0 or 1.
    Bool,
    U32,
    I32,
    F32,
}

/// What an option sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// A field of the title's settings block, at this offset.
    Field { at: usize, kind: Kind },
    /// The render size while an upscaler of ours answers the title's, as
    /// a part of the output size (`apps/larp` `fsr_render_size`).
    UpscalerScale,
    /// The driver's low latency mode (`larp_gpu::reflex`): 0 off, 1 on,
    /// 2 on with boost.
    Reflex,
    /// AMD Radeon Anti-Lag 2 (`larp_gpu::antilag`): 0 off, 1 on.
    AntiLag2,
    /// What answers the title's upscaler (`larp_gpu::dlss`): 0 the
    /// title's own, 2 FSR, 3 XeSS.
    Upscaler,
    /// Which FSR upscaler version (`larp_gpu::fsr`): 3 FSR 3.1, 4 AMD FSR 4,
    /// 5 Cyboman Exact, 6 Cyboman Lite Exact.
    FsrVersion,
    /// The upscaled picture's sharpening (`larp_gpu::sharpen`): 0 off
    /// to 1.
    Sharpening,
    /// Live exposure brightness offset in EV (`larp_gpu::planes`): -2.0 to +2.0.
    Exposure,
    /// The title's depth-of-field blur: 0 off, 1 on.
    DepthOfField,
    /// The title's vignette and screen gradient: 0 off, 1 on.
    Vignette,
    /// The title's heat shimmer pass, selected before pipeline warmup.
    HeatHaze,
    /// Experimental recovery for stuck title weather, enabled at launch.
    WeatherFix,
    /// Offline XStore licence for the Ultimate Edition Upgrade.
    UltimateEdition,
    /// The window as a borderless one over its monitor (`larp_gpu::host::ask_borderless`):
    /// 0 off, 1 on.
    Borderless,
    /// The pictures frame generation makes to each of the title's frames
    /// (`larp_gpu::dlssfg`): 0 none, 1 to 3.
    FrameGeneration,
    /// What generates them (`larp_gpu::dlssfg`): 2 FSR, 3 MVFG, 4 XeSS.
    FrameGenerator,
    /// The levels below the title's choice every streamed texture is asked
    /// for (`larp_gpu::cardmem` `ask_texture_drop`): 0 to 2.
    TextureDetail,
    /// The title's first-person view (`larp_hle::firstperson`): 0 off,
    /// 1 on.
    FirstPerson,
    /// Horizontal first-person FOV override in 16:9-equivalent degrees
    /// (`larp_hle::firstperson::set_fov`): 70..=120, or 0 for title default.
    FirstPersonFov,
    /// Horizontal first-person FOV override inside vehicles
    /// (`larp_hle::firstperson::set_vehicle_fov`): negative follows `FirstPersonFov`,
    /// 0 for title default, or 70..=120.
    FirstPersonVehicleFov,
    /// HDR10 output (`larp_gpu::hdr`): 0 off, 1 on (restart required).
    Hdr,
    /// Optional WorldSmith story-mode trainer, loaded once at startup.
    WorldSmith,
    /// Optional Kerosene story-mode trainer, loaded once at startup.
    Kerosene,
    /// Legacy shader multiplication: 0 exact, 1 data mode.
    LegacyMul,
    /// Mouse and keyboard as in Darner (`larp_hle` `gameinput::mnk`): 0 off, 1 on.
    DarnerMouse,
    RightStickKey(usize),
    /// Display language for the layer's menu, overlay and advisor
    /// (`larp_core::i18n`): index into `LANGUAGE_TAGS`, or `None` for auto.
    Language,
    /// Toggles the 13 `Advanced` title graphics/shadow keys that Sousa's
    /// PS5 Pro preset raises or enables, leaving all other settings untouched.
    Ps5Preset,
    /// A size, two u32 fields of the title's settings block: the width at
    /// `width_at`, the height at `height_at`. Its choices' values are
    /// [`size`]'s.
    OutputSize { width_at: usize, height_at: usize },
}

impl Target {
    /// Describes defaults that the settings editor does not supply as values.
    pub const fn layer_default(self) -> Option<&'static str> {
        match self {
            Target::Field { .. }
            | Target::OutputSize { .. }
            | Target::DepthOfField
            | Target::Vignette
            | Target::HeatHaze
            | Target::UltimateEdition
            | Target::Upscaler
            | Target::UpscalerScale
            | Target::Sharpening
            | Target::Borderless
            | Target::FrameGeneration
            | Target::FrameGenerator => None,
            Target::Exposure => Some("0.0 EV"),
            Target::Reflex => Some("on"),
            Target::AntiLag2 | Target::FsrVersion => Some("auto"),
            Target::TextureDetail => Some("full"),
            Target::Language => Some("English"),
            Target::FirstPerson => Some("off"),
            Target::FirstPersonFov => Some("title"),
            Target::FirstPersonVehicleFov => Some("same as 1P FOV"),
            Target::Hdr => Some("off"),
            Target::WeatherFix => Some("on"),
            Target::WorldSmith | Target::Kerosene => Some("off"),
            Target::LegacyMul => Some(larp_core::startup::DEFAULT_LEGACY_MUL),
            Target::DarnerMouse => Some("off"),
            Target::RightStickKey(_) => Some("use bindings file"),
            Target::Ps5Preset => Some("off"),
        }
    }

    /// Whether it sets fields of the title's settings block (else it is one
    /// of the layer's own options).
    pub const fn in_block(self) -> bool {
        match self {
            Target::Field { .. } | Target::OutputSize { .. } => true,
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
            | Target::Ps5Preset => false,
        }
    }
}

/// A size as one number, a [`Choice`]'s value for [`Target::OutputSize`]:
/// width x 65536 + height. Both sides are below 65536, so the number is
/// below 2^32 and an f64 holds it exactly; [`size_of`] gives the two back.
pub const fn size(width: u32, height: u32) -> f64 {
    (width as u64 * 65536 + height as u64) as f64
}

/// The width and the height of a number made by [`size`].
pub fn size_of(v: f64) -> (u32, u32) {
    let n = v as u64;
    ((n >> 16) as u32, (n & 0xFFFF) as u32)
}

/// When a changed value reaches the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// While it runs: the title does not list the field among those
    /// whose change needs a restart (`frame_settings_needs_restart_cmp`),
    /// and the change goes the way the title's own changes go (its
    /// settings manager's set, then its commit at the manager's update).
    Now,
    /// While it runs, by the title's frame reset: the title lists the
    /// field among those whose change it keeps apart
    /// (`frame_settings_needs_restart_cmp`). Its settings manager's set
    /// puts such a change into its restart-pending block and asks for a
    /// frame reset; at the next frame boundary the render thread commits
    /// the block, gives the alias pool back, runs the 48 callbacks that
    /// make the targets, pools and passes again from the current
    /// settings, and builds the pool anew (the frame reset).
    /// The change goes to the same set as one that takes
    /// effect at once.
    Reset,
    /// At the next start, for the reason given: the field's only reader
    /// runs once.
    Start(&'static str),
}

/// The page of the menu and the section of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    General,
    Graphics,
    Gameplay,
    Controls,
    /// The title's own rendering, shadow, lighting, and detail settings.
    Advanced,
    Startup,
}

impl Page {
    pub const ALL: [Self; 6] = [
        Self::General,
        Self::Graphics,
        Self::Gameplay,
        Self::Controls,
        Self::Advanced,
        Self::Startup,
    ];
}

/// One value offered: its text in the file and the menu, and the number
/// stored (as the field's kind; for one of the layer's own options, as its
/// [`Target`] says).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Choice {
    pub text: &'static str,
    pub value: f64,
}

/// One option of the file and the menu.
#[derive(Debug, Clone, Copy)]
pub struct Setting {
    /// The file's key (ours, not the title's).
    pub key: &'static str,
    pub page: Page,
    pub label: &'static str,
    /// What it does, in one line.
    pub about: &'static str,
    pub target: Target,
    pub choices: &'static [Choice],
    pub when: When,
}

const fn c(text: &'static str, value: f64) -> Choice {
    Choice { text, value }
}

const LOOK_KEYS: &[Choice] = &[
    c("A", 65.0),
    c("B", 66.0),
    c("C", 67.0),
    c("D", 68.0),
    c("E", 69.0),
    c("F", 70.0),
    c("G", 71.0),
    c("H", 72.0),
    c("I", 73.0),
    c("J", 74.0),
    c("K", 75.0),
    c("L", 76.0),
    c("M", 77.0),
    c("N", 78.0),
    c("O", 79.0),
    c("P", 80.0),
    c("Q", 81.0),
    c("R", 82.0),
    c("S", 83.0),
    c("T", 84.0),
    c("U", 85.0),
    c("V", 86.0),
    c("W", 87.0),
    c("X", 88.0),
    c("Y", 89.0),
    c("Z", 90.0),
    c("Left", 37.0), c("Up", 38.0), c("Right", 39.0), c("Down", 40.0),
];

const SWITCH: &[Choice] = &[c("off", 0.0), c("on", 1.0)];
/// The title's quality levels (its enum table 0x146D70D18 also has
/// Custom 4 and Special 5, which are not offered).
const QUALITY: &[Choice] = &[c("low", 0.0), c("medium", 1.0), c("high", 2.0), c("ultra", 3.0)];

const fn field(at: usize, kind: Kind) -> Target {
    Target::Field { at, kind }
}

const fn advanced(
    key: &'static str,
    label: &'static str,
    about: &'static str,
    at: usize,
    kind: Kind,
    choices: &'static [Choice],
    when: When,
) -> Setting {
    Setting { key, page: Page::Advanced, label, about, target: field(at, kind), choices, when }
}

/// The 13 `Advanced` title keys that Sousa's PS5 Pro preset raises or enables
/// relative to Series X defaults, paired with their preset values.
pub const PS5_PRESET_TITLE_KEYS: &[(&str, &str)] = &[
    ("directional_screen_space_shadow_quality", "2"),
    ("fur_display_quality", "high"),
    ("global_illumination_quality", "high"),
    ("lighting_quality", "high"),
    ("map_msaa", "on"),
    ("particle_quality", "high"),
    ("pom_quality", "high"),
    ("reflection_quality", "high"),
    ("shadow_alpha_shadow_quality", "high"),
    ("shadow_grass_shadows", "high"),
    ("shadow_long_shadows", "on"),
    ("subsurface_scatter_quality", "high"),
    ("tree_tessellation_enabled", "on"),
];

/// Every option, in the order of the file and the menu. Left out of the
/// title's graphics, advanced graphics and video parts: what the layer's
/// presentation decides on this host (adapter and output, the other
/// resolutions, refresh rate, the window, triple buffering) and the HDR
/// fields (the layer's swap chain is not an HDR one).
pub const SETTINGS: &[Setting] = &[
    Setting {
        key: "borderless",
        page: Page::General,
        label: "Borderless fullscreen",
        about: "Press A or Enter to switch between fullscreen and your previous window layout. Alt+Enter does the same.",
        target: Target::Borderless,
        choices: SWITCH,
        when: When::Now,
    },
    Setting {
        key: "language",
        page: Page::General,
        label: "Language",
        about: "Display language for the menu, performance overlay and advisor. Takes effect immediately.",
        target: Target::Language,
        choices: &[
            c("en", 0.0),
            c("de", 1.0),
            c("fr", 2.0),
            c("pl", 3.0),
            c("tr", 4.0),
            c("zh-CN", 5.0),
            c("zh-TW", 6.0),
        ],
        when: When::Now,
    },
    Setting {
        key: "resolution",
        page: Page::Graphics,
        label: "Resolution",
        about: "Output size the title renders at: its window, its back buffers and the targets sized from the output (the render size is a part of it).",
        // video.resolutionFullscreen: frame_settings_fill_device_cfg copies
        // it into the device config and takes the mode of that size from
        // the title's own fixed list (these five sizes; one not in it
        // becomes a listed one there, while the frame resets take the
        // setting as it is). rdev_init makes the window and the back
        // buffers at the config's size, once; nothing makes the back
        // buffers again for a changed size.
        target: Target::OutputSize { width_at: 0x654, height_at: 0x658 },
        choices: &[
            c("3840x2160", size(3840, 2160)),
            c("2560x1440", size(2560, 1440)),
            c("1920x1080", size(1920, 1080)),
            c("1664x936", size(1664, 936)),
            c("1280x720", size(1280, 720)),
        ],
        when: When::Start("the title makes its window and back buffers at this size once, at start"),
    },
    Setting {
        key: "frame_rate",
        page: Page::Graphics,
        label: "Frame-rate cap",
        about: "Enter an FPS cap from 1 to 1000. Leave it blank to restore the default of 60 FPS.",
        // video.frameRateLimit: frame_settings_apply_display_q makes the
        // target interval and the game timer's least step from it at
        // every apply.
        target: field(0x660, Kind::U32),
        choices: &[c("30", 30.0), c("40", 40.0), c("60", 60.0)],
        when: When::Now,
    },
    Setting {
        key: "upscaler",
        page: Page::Graphics,
        label: "Upscaler",
        about: "Use AMD FSR (FSR 4 where supported, otherwise FSR 3.1) or Intel XeSS. Off uses the game's own upscaler at two thirds of the output size.",
        target: Target::Upscaler,
        choices: &[c("off", 0.0), c("fsr", 2.0), c("xess", 3.0)],
        when: When::Reset,
    },
    Setting {
        key: "fsr_version",
        page: Page::Graphics,
        label: "FSR version",
        about: "Selects FSR 3.1, AMD FSR 4, Cyboman Exact, or Cyboman Lite Exact. Default uses Cyboman Lite Exact when available, otherwise the newest AMD FSR version supported.",
        target: Target::FsrVersion,
        choices: &[
            c("fsr3", 3.0),
            c("fsr4", 4.0),
            c("cyboman_exact", 5.0),
            c("cyboman_lite_exact", 6.0),
        ],
        when: When::Reset,
    },
    Setting {
        key: "upscaler_mode",
        page: Page::Graphics,
        label: "Upscaler mode",
        about: "Render size with FSR or XeSS as a fraction of each output dimension: native 1, quality 0.667, balanced 0.58, performance 0.5, ultra performance 0.333, rounded to the nearest multiple of 16 pixels.",
        target: Target::UpscalerScale,
        choices: &[
            c("native", 1.0),
            c("quality", 2.0 / 3.0),
            c("balanced", 0.58),
            c("performance", 0.5),
            c("ultra performance", 1.0 / 3.0),
        ],
        when: When::Reset,
    },
    Setting {
        key: "upscaler_sharpening",
        page: Page::Graphics,
        label: "Upscaler sharpening",
        about: "Adjusts FSR's built-in sharpening. This setting applies only when FSR is active.",
        target: Target::Sharpening,
        choices: &[
            c("off", 0.0),
            c("0.1", 0.1),
            c("0.2", 0.2),
            c("0.3", 0.3),
            c("0.4", 0.4),
            c("0.5", 0.5),
            c("0.6", 0.6),
            c("0.7", 0.7),
            c("0.8", 0.8),
            c("0.9", 0.9),
            c("1", 1.0),
        ],
        when: When::Now,
    },
    Setting {
        key: "exposure",
        page: Page::Graphics,
        label: "Exposure (EV)",
        about: "Live brightness offset in EV for the finished picture (-2.0 to +2.0 EV). Works immediately without restarting.",
        target: Target::Exposure,
        choices: &[
            c("-2.0", -2.0),
            c("-1.5", -1.5),
            c("-1.0", -1.0),
            c("-0.75", -0.75),
            c("-0.5", -0.5),
            c("-0.25", -0.25),
            c("0.0", 0.0),
            c("+0.25", 0.25),
            c("+0.5", 0.5),
            c("+0.75", 0.75),
            c("+1.0", 1.0),
            c("+1.5", 1.5),
            c("+2.0", 2.0),
        ],
        when: When::Now,
    },
    Setting {
        key: "frame_generation",
        page: Page::Graphics,
        label: "Frame generation",
        about: "Generates one to three frames between game frames (2x to 4x). FSR generates one extra frame. Requires FSR or XeSS upscaling.",
        target: Target::FrameGeneration,
        choices: &[c("off", 0.0), c("2x", 1.0), c("3x", 2.0), c("4x", 3.0)],
        when: When::Now,
    },
    Setting {
        key: "frame_generator",
        page: Page::Graphics,
        label: "Frame generator",
        about: "Choose FSR, Larp's motion-vector frame generator (MVFG), or XeSS. Switching to or from XeSS frame generation rebuilds the display after F10 closes.",
        target: Target::FrameGenerator,
        choices: &[c("fsr", 2.0), c("mvfg", 3.0), c("xess", 4.0)],
        when: When::Now,
    },
    Setting {
        key: "reflex",
        page: Page::Graphics,
        label: "NVIDIA Reflex",
        about: "The driver starts each frame's game tick as late as the card can take the frame, so what the pad does shows sooner. Boost also holds the card at its highest clock. NVIDIA cards.",
        target: Target::Reflex,
        choices: &[c("off", 0.0), c("on", 1.0), c("boost", 2.0)],
        when: When::Now,
    },
    Setting {
        key: "antilag2",
        page: Page::Graphics,
        label: "AMD Anti-Lag 2",
        about: "Reduces input latency on AMD cards by delaying each game tick. The default pauses during FSR and MVFG frame generation. Select On to keep it active.",
        target: Target::AntiLag2,
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
    },
    Setting {
        key: "texture_detail",
        page: Page::Graphics,
        label: "Texture detail",
        about: "Streamed textures one or two levels coarser than the title asks for, at every distance: each level down takes about three quarters off the nearest textures' memory on the card. For a card whose memory fills (the VRAM row of the panel, F9).",
        target: Target::TextureDetail,
        choices: &[c("full", 0.0), c("1 level down", 1.0), c("2 levels down", 2.0)],
        when: When::Now,
    },
    Setting {
        key: "depth_of_field",
        page: Page::Gameplay,
        label: "Depth of field",
        about: "Blurs parts of the scene outside the camera's focus.",
        target: Target::DepthOfField,
        choices: SWITCH,
        when: When::Start("depth of field is set when the shaders are translated"),
    },
    Setting {
        key: "first_person",
        page: Page::Gameplay,
        label: "First-person view",
        about: "The view from the character's eyes, on foot and driving (the title has it, no control of its reaches it). F7 switches it too. Game build 1.0.2.1 only.",
        target: Target::FirstPerson,
        choices: SWITCH,
        when: When::Now,
    },
    Setting {
        key: "first_person_fov",
        page: Page::Gameplay,
        label: "First-person FOV",
        about: "Horizontal first-person field of view (16:9 equivalent, 70 to 120 in steps of 5). Preserves ADS zoom ratios proportionally. Game build 1.0.2.1 only.",
        target: Target::FirstPersonFov,
        choices: &[
            c("70", 70.0),
            c("75", 75.0),
            c("80", 80.0),
            c("85", 85.0),
            c("90", 90.0),
            c("95", 95.0),
            c("100", 100.0),
            c("105", 105.0),
            c("110", 110.0),
            c("115", 115.0),
            c("120", 120.0),
        ],
        when: When::Now,
    },
    Setting {
        key: "first_person_vehicle_fov",
        page: Page::Gameplay,
        label: "First-person vehicle FOV",
        about: "Horizontal first-person field of view inside vehicles (16:9 equivalent, 70 to 120 in steps of 5, or title default). Follows First-person FOV when left at default. Game build 1.0.2.1 only.",
        target: Target::FirstPersonVehicleFov,
        choices: &[
            c("title", 0.0),
            c("70", 70.0),
            c("75", 75.0),
            c("80", 80.0),
            c("85", 85.0),
            c("90", 90.0),
            c("95", 95.0),
            c("100", 100.0),
            c("105", 105.0),
            c("110", 110.0),
            c("115", 115.0),
            c("120", 120.0),
        ],
        when: When::Now,
    },
    Setting {
        key: "hdr",
        page: Page::Graphics,
        label: "HDR output",
        about: "Enables native HDR10 output. Requires an HDR-capable display and HDR enabled in Windows; takes effect after restarting the game.",
        target: Target::Hdr,
        choices: SWITCH,
        when: When::Start("the swap chain's color space is chosen once, at start"),
    },
    Setting {
        key: "weather_fix",
        page: Page::Gameplay,
        label: "Weather fix",
        about: "Experimental fix for expired weather holds and weather locks left by scripts. Seasons follow story progress. Game build 1.0.2.1 only.",
        target: Target::WeatherFix,
        choices: SWITCH,
        when: When::Start("the weather hook is installed before the title starts"),
    },
    Setting {
        key: "ultimate_edition",
        page: Page::Gameplay,
        label: "Ultimate Edition",
        about: "Enable the Ultimate Edition Upgrade you own for offline play. Restart Larp to apply this setting.",
        target: Target::UltimateEdition,
        choices: SWITCH,
        when: When::Start("the title checks add-on licences at startup"),
    },
    Setting {
        key: "worldsmith",
        page: Page::Gameplay,
        label: "WorldSmith mod menu",
        about: "WorldSmith by worldsmithh. Press F8 in story mode after enabling it and restarting.",
        target: Target::WorldSmith,
        choices: SWITCH,
        when: When::Start("WorldSmith installs its game hooks at startup"),
    },
    Setting {
        key: "kerosene",
        page: Page::Gameplay,
        label: "Kerosene mod menu",
        about: "Kerosene by ACDevkit. Press F4 or RB + D-pad right in story mode after enabling it and restarting.",
        target: Target::Kerosene,
        choices: SWITCH,
        when: When::Start("Kerosene installs its game hooks at startup"),
    },
    Setting {
        key: "darner_mouse",
        page: Page::Controls,
        label: "Mouse and keyboard (Darner)",
        about: "The mouse turns the camera 1:1 and uses [darner_bindings] in settings.ini. Click into the window to capture the mouse. F6 releases it. [ and ] change the sensitivity. Off uses right-stick emulation.",
        target: Target::DarnerMouse,
        choices: SWITCH,
        when: When::Now,
    },
    Setting {
        key: "right_stick_left",
        page: Page::Controls,
        label: "Right stick left",
        about: "Keyboard override for this direction. Default uses the active bindings file.",
        target: Target::RightStickKey(0),
        choices: LOOK_KEYS,
        when: When::Now,
    },
    Setting {
        key: "right_stick_right",
        page: Page::Controls,
        label: "Right stick right",
        about: "Keyboard override for this direction. Default uses the active bindings file.",
        target: Target::RightStickKey(1),
        choices: LOOK_KEYS,
        when: When::Now,
    },
    Setting {
        key: "right_stick_down",
        page: Page::Controls,
        label: "Right stick down",
        about: "Keyboard override for this direction. Default uses the active bindings file.",
        target: Target::RightStickKey(2),
        choices: LOOK_KEYS,
        when: When::Now,
    },
    Setting {
        key: "right_stick_up",
        page: Page::Controls,
        label: "Right stick up",
        about: "Keyboard override for this direction. Default uses the active bindings file.",
        target: Target::RightStickKey(3),
        choices: LOOK_KEYS,
        when: When::Now,
    },
    Setting {
        key: "scaling_mode",
        page: Page::Graphics,
        label: "Render scale (title's)",
        about: "The game's render size relative to the output size. FSR or XeSS sets the render size when active.",
        // advancedGraphics.scalingMode: frame_render_ratio_by_mode_q.
        target: field(0x594, Kind::I32),
        choices: &[
            c("1/1", 0.0),
            c("1/2", 1.0),
            c("2/3", 2.0),
            c("3/4", 3.0),
            c("4/5", 4.0),
            c("5/6", 5.0),
            c("7/8", 6.0),
            c("9/10", 7.0),
            c("11/12", 8.0),
            c("14/15", 9.0),
            c("29/30", 10.0),
        ],
        when: When::Reset,
    },
    Setting {
        key: "taa",
        page: Page::Graphics,
        label: "Temporal anti-aliasing",
        about: "The title's temporal anti-aliasing. Defaults to 1. Set 0 to turn it off or 2 to use the title's alternate mode.",
        // graphics.taa: frame_settings_apply_sharpen_taa_fsr (> 0, == 1).
        target: field(0x4CC, Kind::I32),
        choices: &[c("0", 0.0), c("1", 1.0), c("2", 2.0)],
        when: When::Reset,
    },
    Setting {
        key: "vignette",
        page: Page::Graphics,
        label: "Vignette",
        about: "Darkens the corners and edges of the picture. Applies immediately on game build 1.0.2.1.",
        target: Target::Vignette,
        choices: SWITCH,
        when: When::Now,
    },
    Setting {
        key: "heat_haze",
        page: Page::Graphics,
        label: "Heat haze",
        about: "Draws the shimmer over hot air, roads, and exhausts. Defaults to off.",
        target: Target::HeatHaze,
        choices: SWITCH,
        when: When::Start("the heat-haze pipeline is selected at startup"),
    },
    Setting {
        key: "motion_blur",
        page: Page::Graphics,
        label: "Motion blur",
        about: "The title's motion blur.",
        // advancedGraphics.motionBlur: frame_settings_apply_motion_blur.
        target: field(0x56C, Kind::Bool),
        choices: SWITCH,
        when: When::Reset,
    },
    Setting {
        key: "motion_blur_limit",
        page: Page::Graphics,
        label: "Motion blur limit",
        about: "Longest blur, the limit of the motion blur's length (the title's default is 16).",
        // advancedGraphics.motionBlurLimit: read every frame by
        // frame_settings_apply_motion_blur.
        target: field(0x570, Kind::F32),
        choices: &[c("4", 4.0), c("8", 8.0), c("12", 12.0), c("16", 16.0), c("24", 24.0), c("32", 32.0)],
        when: When::Now,
    },
    Setting {
        key: "motion_blur_scale",
        page: Page::Graphics,
        label: "Motion blur scale",
        about: "Strength of the motion blur, a factor on its length (the title's default is 1).",
        target: field(0x574, Kind::F32),
        choices: &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0)],
        when: When::Now,
    },
    Setting {
        key: "gamma",
        page: Page::Graphics,
        label: "Gamma",
        about: "The picture's gamma, 2.4 at the title's default of 15 (gamma x 0.0533 + 1.6).",
        // graphics.gamma: frame_render_settings_init_q at the renderer's
        // start, and frame_settings_listener_gamma_q, a listener of the
        // settings manager's, at every apply that changes it.
        target: field(0x490, Kind::U32),
        choices: &[
            c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0), c("5", 5.0), c("6", 6.0), c("7", 7.0),
            c("8", 8.0), c("9", 9.0), c("10", 10.0), c("11", 11.0), c("12", 12.0), c("13", 13.0), c("14", 14.0),
            c("15", 15.0), c("16", 16.0), c("17", 17.0), c("18", 18.0), c("19", 19.0), c("20", 20.0), c("21", 21.0),
            c("22", 22.0), c("23", 23.0), c("24", 24.0), c("25", 25.0), c("26", 26.0), c("27", 27.0), c("28", 28.0),
            c("29", 29.0), c("30", 30.0),
        ],
        when: When::Now,
    },
    Setting {
        key: "sync_interval",
        page: Page::Graphics,
        label: "Sync interval",
        about: "Display refreshes a frame; it sets the frame rate only while the frame-rate cap is 0.",
        // video.vSync: frame_settings_target_fps.
        target: field(0x664, Kind::U32),
        choices: &[c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0)],
        when: When::Reset,
    },
    Setting {
        key: "legacy_mul",
        page: Page::Graphics,
        label: "Legacy shader multiply",
        about: "Data mode assumes finite shader inputs to skip some zero checks. Overflow and signed zero can change the results.",
        target: Target::LegacyMul,
        choices: &[c("exact", 0.0), c("data", 1.0)],
        when: When::Start("the multiply mode is fixed before shader translation"),
    },
    Setting {
        key: "ps5_preset",
        page: Page::Advanced,
        label: "PS5 Pro preset",
        about: "Raises 13 title keys to PS5 Pro values without touching upscaling, FG, or lowered keys. Off restores title values.",
        target: Target::Ps5Preset,
        choices: SWITCH,
        when: When::Reset,
    },
    advanced("desired_fps", "Desired frame rate", "A frame rate the title keeps beside the cap; no reader of it was found.", 0x49c, Kind::U32, &[c("30", 30.0), c("40", 40.0), c("60", 60.0)], When::Now),
    advanced("directional_shadow_quality", "Sun shadow quality", "Quality of the sun's shadows.", 0x4a0, Kind::I32, QUALITY, When::Reset),
    advanced("global_illumination_quality", "Global illumination quality", "Quality of the global illumination.", 0x4a8, Kind::I32, QUALITY, When::Reset),
    advanced("graphics_quality_preset", "Graphics quality preset", "The title's graphics preset number; no reader of it was found.", 0x4ac, Kind::F32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0)], When::Now),
    advanced("lighting_quality", "Lighting quality", "Quality of the lighting.", 0x4b4, Kind::I32, QUALITY, When::Now),
    advanced("local_shadow_quality", "Local shadow quality", "Quality of the shadows of local lights.", 0x4b8, Kind::I32, QUALITY, When::Reset),
    advanced("mirror_quality", "Mirror quality", "Quality of mirror reflections.", 0x4bc, Kind::I32, QUALITY, When::Reset),
    advanced("particle_quality", "Particle quality", "Quality of particles.", 0x4c0, Kind::I32, QUALITY, When::Now),
    advanced("reflection_quality", "Reflection quality", "Quality of reflections.", 0x4c4, Kind::I32, QUALITY, When::Reset),
    advanced("subsurface_scatter_quality", "Subsurface scattering", "Quality of subsurface scattering (skin and the like).", 0x4c8, Kind::I32, QUALITY, When::Reset),
    advanced("tessellation", "Tessellation", "Tessellation level.", 0x4d0, Kind::I32, QUALITY, When::Now),
    advanced("texture_quality", "Texture quality", "Texture quality; no reader of it was found.", 0x4d4, Kind::I32, QUALITY, When::Now),
    advanced("volumetrics_quality", "Volumetrics quality", "Quality of volumetric effects (fog, light shafts).", 0x4d8, Kind::I32, QUALITY, When::Now),
    advanced("water_quality", "Water quality", "Quality of water.", 0x4dc, Kind::I32, QUALITY, When::Now),
    advanced("async_compute_enabled", "Asynchronous compute", "Lets the title run work on its asynchronous compute queue.", 0x4f0, Kind::Bool, SWITCH, When::Now),
    advanced("alpha_transmission", "Light through thin surfaces", "Quality of light through thin surfaces (leaves, cloth).", 0x4f4, Kind::I32, QUALITY, When::Now),
    advanced("bvh_quality", "Ray-tracing structure quality", "Quality of the ray-tracing structures.", 0x4f8, Kind::I32, QUALITY, When::Now),
    advanced("damage_models_enabled", "Damage models", "Damage models of vehicles and objects.", 0x4fc, Kind::Bool, SWITCH, When::Now),
    advanced("decal_quality", "Decal quality", "Quality of decals.", 0x500, Kind::I32, QUALITY, When::Now),
    advanced("decoration_resolution_shift", "Decoration texture shift", "Resolution of decoration textures, as a power-of-two shift down.", 0x504, Kind::I32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0)], When::Reset),
    advanced("deepsurface_quality", "Deep surface quality", "Quality of deep surfaces (snow, mud, sand that deforms).", 0x508, Kind::I32, QUALITY, When::Reset),
    advanced("directional_screen_space_shadow_quality", "Sun screen-space shadows", "Quality of the sun's screen-space shadows.", 0x50c, Kind::F32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0)], When::Now),
    advanced("fur_display_quality", "Fur display quality", "Quality of fur.", 0x514, Kind::I32, QUALITY, When::Now),
    advanced("grass_lod", "Grass detail distance", "Distance scale of grass detail.", 0x518, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    advanced("hair_gpu_memory_budget", "Hair memory budget", "Memory budget of hair on the card.", 0x51c, Kind::I32, QUALITY, When::Now),
    advanced("hair_simulation_quality", "Hair simulation quality", "Quality of the hair simulation.", 0x520, Kind::I32, QUALITY, When::Now),
    advanced("lod_scale", "Object detail distance", "Distance scale of object detail.", 0x524, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    advanced("tex_lod_scale_global", "Texture distance, all", "Texture detail distance scale, all textures.", 0x528, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    advanced("tex_lod_scale_mat_high", "Texture distance, high mat.", "Texture detail distance scale, high-detail materials.", 0x52c, Kind::F32, &[c("0.0625", 0.0625), c("0.125", 0.125), c("0.1875", 0.1875), c("0.25", 0.25), c("0.375", 0.375), c("0.5", 0.5), c("1", 1.0)], When::Now),
    advanced("tex_lod_scale_mat_med", "Texture distance, medium mat.", "Texture detail distance scale, medium-detail materials.", 0x530, Kind::F32, &[c("0.125", 0.125), c("0.25", 0.25), c("0.375", 0.375), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("2", 2.0)], When::Now),
    advanced("tex_lod_scale_mat_low", "Texture distance, low mat.", "Texture detail distance scale, low-detail materials.", 0x534, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    advanced("tex_lod_scale_buildings", "Texture distance, buildings", "Texture detail distance scale, buildings.", 0x538, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    advanced("tex_lod_scale_objects", "Texture distance, objects", "Texture detail distance scale, objects.", 0x53c, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    advanced("tex_lod_scale_hd", "Texture distance, HD models", "Texture detail distance scale, high-detail models.", 0x540, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    advanced("tex_lod_scale_orphan_hd", "Texture distance, lone HD", "Texture detail distance scale, high-detail models without a parent.", 0x544, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    advanced("tex_lod_scale_lod", "Texture distance, distant", "Texture detail distance scale, distant models.", 0x548, Kind::F32, &[c("0.5", 0.5), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("3", 3.0), c("4", 4.0), c("8", 8.0)], When::Now),
    advanced("tex_lod_scale_slod1", "Texture distance, far 1", "Texture detail distance scale, far models, level 1.", 0x54c, Kind::F32, &[c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0), c("6", 6.0), c("8", 8.0), c("16", 16.0)], When::Now),
    advanced("tex_lod_scale_slod2", "Texture distance, far 2", "Texture detail distance scale, far models, level 2.", 0x550, Kind::F32, &[c("2", 2.0), c("4", 4.0), c("6", 6.0), c("8", 8.0), c("12", 12.0), c("16", 16.0), c("32", 32.0)], When::Now),
    advanced("tex_lod_scale_slod3", "Texture distance, far 3", "Texture detail distance scale, far models, level 3.", 0x554, Kind::F32, &[c("4", 4.0), c("8", 8.0), c("12", 12.0), c("16", 16.0), c("24", 24.0), c("32", 32.0), c("64", 64.0)], When::Now),
    advanced("tex_lod_scale_slod4", "Texture distance, far 4", "Texture detail distance scale, far models, level 4.", 0x558, Kind::F32, &[c("8", 8.0), c("16", 16.0), c("24", 24.0), c("32", 32.0), c("48", 48.0), c("64", 64.0), c("128", 128.0)], When::Now),
    advanced("small_cull_threshold", "Small object cull size", "Size under which small objects are not drawn.", 0x55c, Kind::F32, &[c("0", 0.0), c("0.5", 0.5), c("1", 1.0), c("2", 2.0), c("4", 4.0)], When::Now),
    advanced("max_tex_upgrades_per_frame", "Texture upgrades a frame", "Texture detail upgrades the streamer makes a frame at most.", 0x560, Kind::I32, &[c("1", 1.0), c("2", 2.0), c("5", 5.0), c("10", 10.0), c("20", 20.0), c("40", 40.0)], When::Now),
    advanced("texture_streaming_quality", "Texture streaming quality", "Quality of texture streaming.", 0x564, Kind::I32, QUALITY, When::Now),
    advanced("lens_flares_screen_res_div_exponent", "Lens flare resolution shift", "Resolution of lens flares, as a power-of-two division of the screen.", 0x568, Kind::I32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0)], When::Now),
    advanced("ped_max_texture_quality", "People texture limit", "Highest texture quality of people.", 0x57c, Kind::I32, QUALITY, When::Now),
    advanced("ped_prop_max_texture_quality", "People props texture limit", "Highest texture quality of people's props.", 0x580, Kind::I32, QUALITY, When::Now),
    advanced("pom_quality", "Parallax occlusion quality", "Quality of parallax occlusion mapping.", 0x584, Kind::I32, QUALITY, When::Now),
    advanced("rt_directional_shadows", "Ray-traced sun shadows", "Ray-traced shadows of the sun.", 0x588, Kind::I32, QUALITY, When::Now),
    advanced("rt_local_shadows", "Ray-traced local shadows", "Ray-traced shadows of local lights.", 0x58c, Kind::I32, QUALITY, When::Now),
    advanced("rt_lod_light_shadows", "Ray-traced distant lights", "Ray-traced shadows of distant lights.", 0x590, Kind::Bool, SWITCH, When::Now),
    advanced("rt_dynamic_shadows", "Ray-traced moving shadows", "Ray-traced shadows of moving objects.", 0x591, Kind::Bool, SWITCH, When::Now),
    advanced("shadow_alpha_shadow_quality", "See-through shadow quality", "Quality of shadows of see-through surfaces.", 0x59c, Kind::I32, QUALITY, When::Now),
    advanced("shadow_alpha_tinted_shadows", "Tinted see-through shadows", "Tinted shadows of see-through surfaces.", 0x5a0, Kind::Bool, SWITCH, When::Now),
    advanced("shadow_grass_shadows", "Grass shadows", "Quality of grass shadows.", 0x5a4, Kind::I32, QUALITY, When::Now),
    advanced("shadow_long_shadows", "Long shadows", "Long shadows.", 0x5a8, Kind::Bool, SWITCH, When::Now),
    advanced("shadow_particle_shadows", "Particle shadows", "Shadows of particles.", 0x5a9, Kind::Bool, SWITCH, When::Now),
    advanced("shadow_soft_shadows", "Soft shadows", "Soft shadows.", 0x5ac, Kind::I32, QUALITY, When::Reset),
    advanced("sharpen_intensity", "Sharpening strength (adv.)", "A second sharpening strength, of the advanced part; no reader of it was found.", 0x5b4, Kind::F32, &[c("0", 0.0), c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.25", 1.25), c("1.5", 1.5), c("2", 2.0)], When::Now),
    advanced("ssro_sample_count", "Screen-space samples", "Samples of the screen-space reflection and occlusion.", 0x5b8, Kind::I32, &[c("1", 1.0), c("2", 2.0), c("4", 4.0), c("8", 8.0)], When::Now),
    advanced("transfer_queues_enabled", "Transfer queues", "Lets the title use its transfer queues.", 0x5c4, Kind::Bool, SWITCH, When::Now),
    advanced("tree_quality", "Tree quality", "Quality of trees.", 0x5c8, Kind::I32, QUALITY, When::Now),
    advanced("tree_tessellation_enabled", "Tree tessellation", "Tessellation of trees.", 0x5cc, Kind::Bool, SWITCH, When::Now),
    advanced("imposter_quality", "Imposter quality", "Quality of imposters (flat stand-ins for distant objects).", 0x5d0, Kind::I32, QUALITY, When::Now),
    advanced("vehicle_lod_bias", "Vehicle detail bias", "Detail bias of vehicles.", 0x5d4, Kind::F32, &[c("-1", -1.0), c("-0.5", -0.5), c("0", 0.0), c("0.5", 0.5), c("1", 1.0)], When::Now),
    advanced("vehicle_max_texture_quality", "Vehicle texture limit", "Highest texture quality of vehicles.", 0x5d8, Kind::I32, QUALITY, When::Now),
    advanced("vehicle_hd_count", "High-detail vehicles", "Vehicles in high detail at once.", 0x5dc, Kind::I32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0), c("6", 6.0), c("8", 8.0)], When::Now),
    advanced("volumetrics_lighting_quality", "Volumetric lighting quality", "Quality of the lighting of volumetric effects.", 0x5e0, Kind::I32, QUALITY, When::Reset),
    advanced("volumetrics_raymarch_resolution_unclamped", "Volumetric full resolution", "Ray marching of volumetric effects at an unclamped resolution.", 0x5e8, Kind::Bool, SWITCH, When::Reset),
    advanced("water_lighting_quality", "Water lighting quality", "Quality of the lighting of water.", 0x5ec, Kind::I32, QUALITY, When::Reset),
    advanced("water_reflection_res_x", "Water reflection width", "Width of the water reflection.", 0x5f0, Kind::I32, &[c("256", 256.0), c("512", 512.0), c("1024", 1024.0), c("2048", 2048.0)], When::Now),
    advanced("water_reflection_res_y", "Water reflection height", "Height of the water reflection.", 0x5f4, Kind::I32, &[c("128", 128.0), c("256", 256.0), c("512", 512.0), c("1024", 1024.0)], When::Now),
    advanced("water_reflection_ssr", "Water screen-space reflection", "Screen-space reflections on water.", 0x5f8, Kind::Bool, SWITCH, When::Now),
    advanced("water_simulation_quality", "Water simulation quality", "Quality of the water simulation.", 0x604, Kind::I32, QUALITY, When::Reset),
    advanced("water_surface_wave_sim_quality", "Water wave simulation", "Quality of the water surface wave simulation.", 0x608, Kind::I32, QUALITY, When::Now),
    advanced("water_tessellation_quality", "Water tessellation", "Tessellation of water.", 0x60c, Kind::I32, QUALITY, When::Now),
    advanced("weapon_max_texture_quality", "Weapon texture limit", "Highest texture quality of weapons.", 0x610, Kind::I32, QUALITY, When::Now),
    advanced("world_height_shadow_quality", "Height-map shadow quality", "Quality of the world height-map shadows.", 0x614, Kind::F32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0)], When::Now),
    advanced("map_msaa", "Map multisampling", "Multisampling of the map.", 0x618, Kind::Bool, SWITCH, When::Now),
    advanced("vrs_enabled", "Variable-rate shading", "Variable-rate shading.", 0x619, Kind::Bool, SWITCH, When::Now),
    advanced("timecycle_quality", "Time-of-day quality", "Quality of the time-of-day effects.", 0x61c, Kind::I32, QUALITY, When::Now),
    advanced("manual_mip_bias", "Texture level bias", "Texture level bias added by hand (below 0 sharper, above 0 blurrier).", 0x620, Kind::F32, &[c("-2", -2.0), c("-1", -1.0), c("-0.5", -0.5), c("0", 0.0), c("0.5", 0.5), c("1", 1.0)], When::Now),
];
