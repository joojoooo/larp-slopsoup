use larp_core::config::STARTUP_SECTION;
use larp_game::settings::{Page, SETTINGS, Setting, When};

/// The section a page's options are in.
pub(super) fn section(page: Page) -> &'static str {
    match page {
        Page::General => "general",
        Page::Graphics => "graphics",
        Page::Gameplay => "gameplay",
        Page::Controls => "controls",
        Page::Untested => "untested",
        Page::Startup => STARTUP_SECTION,
    }
}

/// The values an option takes, for its comment and for a warning.
pub(super) fn values(setting: &Setting) -> String {
    if setting.key == "frame_rate" {
        return format!("default ({} FPS) or 1 to 1000 FPS", super::DEFAULT_FRAME_RATE);
    }
    let numbers: Vec<Option<i64>> = setting
        .choices
        .iter()
        .map(|c| c.text.parse::<i64>().ok().filter(|&n| n as f64 == c.value))
        .collect();
    let consecutive = numbers.len() > 4
        && numbers.iter().all(Option::is_some)
        && numbers
            .windows(2)
            .all(|w| w[1].unwrap() == w[0].unwrap() + 1);
    if consecutive {
        return format!(
            "default, {} to {}",
            setting.choices[0].text,
            setting.choices[setting.choices.len() - 1].text
        );
    }
    let mut out = String::from("default");
    for c in setting.choices {
        out.push_str(", ");
        out.push_str(c.text);
    }
    out
}

/// When a change takes effect, as the file's comments say it (always English).
pub(super) fn when(when: When) -> String {
    match when {
        When::Now => "Takes effect at once.".into(),
        When::Reset => "Takes effect at once: the title makes its renderer's resources again.".into(),
        When::Start(why) => format!("Takes effect at the next start ({why})."),
    }
}

/// Localised version of [`when`] for the F10 overlay menu.
pub(super) fn when_localized(when: When) -> String {
    match when {
        When::Now => larp_core::i18n::text("menu.effect.now").to_owned(),
        When::Reset => larp_core::i18n::text("menu.effect.reset").to_owned(),
        When::Start(why) => larp_core::i18n::format("menu.effect.start", &[&localize_start_reason(why)]),
    }
}

fn localize_start_reason(why: &str) -> &str {
    let key = match why {
        "the title makes its window and back buffers at this size once, at start" => "setting.start_reason.resolution",
        "no hook of the condition of the settings manager's update" => "setting.start_reason.no_update_hook",
        "neither DLSS nor FSR is there, or no hook of the title's frame reset" => "setting.start_reason.no_upscaler_or_reset",
        "depth of field is set when the shaders are translated" => "setting.start_reason.depth_of_field",
        "the multiply mode is fixed before shader translation" => "setting.start_reason.legacy_mul",
        "the swap chain's color space is chosen once, at start" => "setting.start_reason.hdr",
        _ => return why,
    };
    larp_core::i18n::text(key)
}

/// The file as it is written when there is none: every option at its
/// default, which leaves the title's own values.
pub(super) fn default_text() -> String {
    let mut out = String::from(
        "; The compatibility layer's settings for this title: the title's graphics settings, which the
; console build has no menu for, and the layer's own options.
;
; `default` uses the title's value for its options and the layer's value for its own options.
; The F10 menu writes changes here. Start Larp again to apply changes marked Restart.
; Unknown keys and values are reported in the log.
",
    );
    for page in Page::ALL {
        if page == Page::Startup {
            continue;
        }
        out.push('\n');
        if page == Page::Untested {
            out.push_str(
                "; Untested: settings the title reads whose effect on this host is not known. Quality levels:\n\
                 ; low, medium, high, ultra.\n",
            );
        }
        out.push_str(&format!("[{}]\n", section(page)));
        for s in SETTINGS.iter().filter(|s| s.page == page) {
            out.push('\n');
            out.push_str(&format!("; {}. {}\n", s.label, s.about));
            let tail = format!("Values: {}. {}", values(s), when(s.when));
            out.push_str(&format!("; {tail}\n"));
            out.push_str(&format!("{} = default\n", s.key));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use larp_core::config::{Ini, is_menu_section};

    #[test]
    fn menu_changes_leave_launcher_and_binding_sections_intact() {
        let launch = "[LAUNCH] # before game start\nframe_rate = 120\n";
        let darner = "[darner_bindings]\nA = Space\n";
        let mut file = Ini::parse(&format!(
            "[picture]\nframe_rate = 40\n\n[experimental]\nlegacy_mul = data\n\n{launch}\n{darner}"
        ));
        let mut entries = file.entries().filter(|entry| is_menu_section(entry.section));
        let value = entries.next().unwrap().value();
        assert_eq!(value, "40");
        let legacy = entries.next().unwrap();
        assert_eq!((legacy.key, legacy.value()), ("legacy_mul", "data"));
        assert_eq!(entries.count(), 0);
        file.set_menu(section(Page::Graphics), "frame_rate", "60");
        file.set_menu(section(Page::Graphics), "legacy_mul", "exact");
        assert_eq!(
            file.text(),
            format!("[picture]\nframe_rate = 60\n\n[experimental]\nlegacy_mul = exact\n\n{launch}\n{darner}")
        );
    }
}
