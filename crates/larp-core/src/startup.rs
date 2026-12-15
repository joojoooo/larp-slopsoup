//! Settings read before the title opens its window. The same catalogue
//! supplies the F10 editor and validates requests at process startup.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, OnceLock};

use crate::config::{Ini, LAUNCH_SECTION, STARTUP_SECTION, SettingsFile, is_menu_section};

pub const GROUPS: &[&str] = &[
    "Launch & paths",
    "Input",
    "Display",
    "Audio",
    "Performance",
    "Shaders",
    "Diagnostics",
];
pub const DEFAULT: &str = "default";
pub const DEFAULT_LEGACY_MUL: &str = "data";
struct Snapshot {
    file: SettingsFile,
    saved: Vec<Option<String>>,
    values: BTreeMap<&'static str, String>,
}

static SNAPSHOT: OnceLock<Snapshot> = OnceLock::new();

#[derive(Clone, Debug)]
pub enum Input {
    Choice(Vec<&'static str>),
    Switch { presence: bool },
    Integer(i64, i64),
    Float(f64, f64),
    PreloadThreads,
    Path,
    Text,
}

impl Input {
    pub fn choices(&self) -> Option<&[&'static str]> {
        match self {
            Self::Choice(choices) => Some(choices),
            Self::Switch { .. } => Some(&["off", "on"]),
            _ => None,
        }
    }

    fn parse(spec: &'static str) -> Self {
        let mut words = spec.split(',');
        match words.next().unwrap() {
            "choice" => Self::Choice(words.collect()),
            "switch" => Self::Switch { presence: false },
            "presence" => Self::Switch { presence: true },
            "int" => Self::Integer(
                words.next().unwrap().parse().unwrap(),
                words.next().unwrap().parse().unwrap(),
            ),
            "float" => Self::Float(
                words.next().unwrap().parse().unwrap(),
                words.next().unwrap().parse().unwrap(),
            ),
            "threads" => Self::PreloadThreads,
            "path" => Self::Path,
            "text" => Self::Text,
            _ => panic!("unknown startup input type {spec}"),
        }
    }

    pub fn value<'a>(&self, raw: &'a str) -> Result<Option<&'a str>, &'static str> {
        let mut value = raw.trim();
        if matches!(
            self,
            Self::Choice(_)
                | Self::Switch { .. }
                | Self::Integer(..)
                | Self::Float(..)
                | Self::PreloadThreads
        ) {
            value = value.split([';', '#']).next().unwrap_or("").trim();
        }
        if value.is_empty() || value.eq_ignore_ascii_case(DEFAULT) {
            return Ok(None);
        }
        if value.contains(['\n', '\r', '\0']) {
            return Err("Enter a value on one line.");
        }
        let integer = |min, max| {
            value
                .parse::<i64>()
                .is_ok_and(|number| (min..=max).contains(&number))
        };
        match self {
            Self::Choice(choices) => choices
                .iter()
                .copied()
                .find(|choice| choice.eq_ignore_ascii_case(value))
                .map(Some)
                .ok_or("Choose one of the listed values."),
            Self::Switch { .. } => match value.to_ascii_lowercase().as_str() {
                "0" | "off" | "false" | "no" => Ok(Some("off")),
                "1" | "on" | "true" | "yes" => Ok(Some("on")),
                _ => Err("Choose off, on, or Default."),
            },
            Self::Integer(min, max) if !integer(*min, *max) => {
                Err("Enter an integer in the indicated range.")
            }
            Self::Float(min, max)
                if !value
                    .parse::<f64>()
                    .is_ok_and(|number| (*min..=*max).contains(&number)) =>
            {
                Err("Enter a decimal number in the indicated range.")
            }
            Self::PreloadThreads
                if !integer(1, 32)
                    && !["low", "medium", "high", "max"]
                        .iter()
                        .any(|mode| mode.eq_ignore_ascii_case(value)) =>
            {
                Err("Enter low, medium, high, max, or 1 to 32.")
            }
            _ => Ok(Some(value)),
        }
    }

    fn engine_value<'a>(&self, value: &'a str) -> Option<&'a str> {
        match self {
            Self::Switch { .. } if value == "on" => Some("1"),
            Self::Switch { presence: true } => None,
            Self::Switch { presence: false } => Some("0"),
            _ => Some(value),
        }
    }
}

pub struct Setting {
    pub group: usize,
    pub section: &'static str,
    pub key: &'static str,
    pub input: Input,
    pub label: &'static str,
    pub about: &'static str,
    pub default: Option<&'static str>,
}

// group | key (launch keys prefixed with @) | input | label | description
pub static SETTINGS: LazyLock<Vec<Setting>> = LazyLock::new(|| {
    include_str!("startup-settings.txt")
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let [group, name, input, label, about]: [&str; 5] = line
                .splitn(5, '|')
                .collect::<Vec<_>>()
                .try_into()
                .expect("five startup setting columns");
            let (section, key) = match name.strip_prefix('@') {
                Some(key) => (LAUNCH_SECTION, key),
                None => (STARTUP_SECTION, name),
            };
            Setting {
                group: GROUPS
                    .iter()
                    .position(|&title| title == group)
                    .expect("known startup group"),
                section,
                key,
                input: Input::parse(input),
                label,
                about,
                default: input.strip_prefix("switch,"),
            }
        })
        .collect()
});

pub fn read_settings(document: &Ini) -> Vec<Option<String>> {
    let mut saved = vec![None; SETTINGS.len()];
    for entry in document.entries() {
        if let Some(i) = SETTINGS.iter().position(|setting| {
            entry.section.eq_ignore_ascii_case(setting.section)
                && entry.key.eq_ignore_ascii_case(setting.key)
        }) {
            saved[i] = Some(entry.raw.to_owned());
        }
    }
    saved
}

fn legacy_mul_choice(value: &str) -> Option<&'static str> {
    // The F10 settings parser also accepts each choice's numeric value.
    let number = value.parse::<f64>().ok();
    [("exact", 0.0), ("data", 1.0)].into_iter().find_map(|(name, choice)| {
        (value.eq_ignore_ascii_case(name)
            || number.is_some_and(|number| (number - choice).abs() < 1e-4))
        .then_some(name)
    })
}

fn resolved(
    path: &Path,
    document: &Ini,
    saved: &[Option<String>],
) -> BTreeMap<&'static str, String> {
    let mut values = BTreeMap::new();
    for (setting, raw) in SETTINGS.iter().zip(saved) {
        let picked = match setting.input.value(raw.as_deref().unwrap_or_default()) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("settings: [{}] {}: {error}", setting.section, setting.key);
                None
            }
        };
        let Some(value) = picked
            .or(setting.default)
            .and_then(|value| setting.input.engine_value(value))
        else {
            continue;
        };
        let path_value = matches!(setting.input, Input::Path)
            && !(setting.key == "shader_replace"
                && ["off", "0", "false", "no"]
                    .iter()
                    .any(|mode| mode.eq_ignore_ascii_case(value)));
        let value = if path_value {
            path.parent()
                .unwrap_or_else(|| Path::new("."))
                .join(value.trim_matches('"'))
                .to_string_lossy()
                .into_owned()
        } else {
            value.to_owned()
        };
        values.insert(setting.key, value);
    }
    // These graphics and input choices may be read before F10 is initialized.
    // The F10 loader remains responsible for validation and live changes.
    for entry in document
        .entries()
        .filter(|entry| is_menu_section(entry.section))
    {
        if let Some(&key) = ["language", "hdr", "upscaler", "darner_mouse", "legacy_mul"]
            .iter()
            .find(|name| entry.key.eq_ignore_ascii_case(name))
        {
            let raw = entry.value();
            if raw.eq_ignore_ascii_case(DEFAULT) || (raw.is_empty() && key != "legacy_mul") {
                values.remove(key);
            } else if key == "legacy_mul" {
                if let Some(value) = legacy_mul_choice(raw) {
                    values.insert(key, value.to_owned());
                }
            } else {
                values.insert(key, raw.to_ascii_lowercase());
            }
        }
    }
    values
}

/// Read and parse the file once before starting subsystems or worker threads.
pub fn initialize(path: PathBuf) -> anyhow::Result<()> {
    if SNAPSHOT.get().is_none() {
        let file = SettingsFile::read(path)?;
        let saved = read_settings(file.document());
        let values = resolved(file.path(), file.document(), &saved);
        let _ = SNAPSHOT.set(Snapshot {
            file,
            saved,
            values,
        });
    }
    Ok(())
}

pub fn file() -> Option<&'static Path> {
    settings_file().map(SettingsFile::path)
}

pub fn settings_file() -> Option<&'static SettingsFile> {
    SNAPSHOT.get().map(|settings| &settings.file)
}

pub fn section_text(name: &str) -> Option<String> {
    settings_file()?.document().section_text(name)
}

pub fn saved() -> &'static [Option<String>] {
    SNAPSHOT.get().map_or(&[], |settings| &settings.saved)
}

pub fn value(key: &str) -> Option<&'static str> {
    SNAPSHOT
        .get()
        .and_then(|snapshot| snapshot.values.get(key).map(String::as_str))
        .or((key == "legacy_mul").then_some(DEFAULT_LEGACY_MUL))
}

#[derive(Debug, PartialEq, Eq)]
pub struct Unset;

pub fn read(key: &str) -> Result<String, Unset> {
    value(key).map(str::to_owned).ok_or(Unset)
}

pub fn read_os(key: &str) -> Option<OsString> {
    value(key).map(OsString::from)
}

pub fn configured() -> impl Iterator<Item = (&'static str, &'static str)> {
    SNAPSHOT.get().into_iter().flat_map(|settings| {
        settings
            .values
            .iter()
            .map(|(&key, value)| (key, value.as_str()))
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn catalogue_keys_are_unique_and_have_descriptions() {
        let mut keys = HashSet::new();
        for setting in SETTINGS.iter() {
            assert!(
                keys.insert((setting.section, &setting.key)),
                "{}",
                setting.key
            );
            assert!(!setting.label.is_empty());
            assert!(!setting.about.is_empty());
        }
    }

    #[test]
    fn reads_only_matching_sections_with_literal_paths() {
        let values = read_settings(&Ini::parse(
            "[launch]\ngame_dir = A:\\Game #1; Beta\n[graphics]\npreload_threads = low\n[startup]\npreload_threads = max\n",
        ));
        let value = |key| {
            values[SETTINGS
                .iter()
                .position(|setting| setting.key == key)
                .unwrap()]
            .as_deref()
        };
        assert_eq!(value("game_dir"), Some("A:\\Game #1; Beta"));
        assert_eq!(value("preload_threads"), Some("max"));
        assert_eq!(
            Input::PreloadThreads.value("0"),
            Err("Enter low, medium, high, max, or 1 to 32.")
        );
        assert_eq!(Input::PreloadThreads.value("default"), Ok(None));
        assert_eq!(Input::Switch { presence: true }.engine_value("off"), None);
    }

    #[test]
    fn packaged_switch_defaults_are_editable_and_resettable() {
        let path = Path::new("settings.ini");
        let effective = |text| {
            let document = Ini::parse(text);
            resolved(path, &document, &read_settings(&document))
        };
        let defaults = effective("");
        assert_eq!(defaults["show_intro"], "0");
        assert_eq!(defaults["no_mods"], "1");
        assert_eq!(defaults["async_compute"], "1");
        assert_eq!(defaults["keep_game_taa"], "1");
        let overridden = effective(
            "[launch]\nshow_intro = on\n[startup]\nno_mods = off\nasync_compute = off\nkeep_game_taa = off\n",
        );
        assert_eq!(overridden["show_intro"], "1");
        assert_eq!(overridden["no_mods"], "0");
        assert_eq!(overridden["async_compute"], "0");
        assert_eq!(overridden["keep_game_taa"], "0");
        let reset = effective(
            "[launch]\nshow_intro = default\n[startup]\nno_mods = default\nasync_compute = default\nkeep_game_taa = default\n",
        );
        assert_eq!(defaults, reset);
    }

    #[test]
    fn legacy_multiply_uses_data_by_default_and_accepts_explicit_modes() {
        assert_eq!(value("legacy_mul"), Some("data"));
        let explicit = |text| {
            let document = Ini::parse(text);
            resolved(Path::new("settings.ini"), &document, &read_settings(&document))
                .remove("legacy_mul")
        };
        assert_eq!(
            explicit("[graphics]\nlegacy_mul = ExAcT\n").as_deref(),
            Some("exact")
        );
        assert_eq!(
            explicit("[graphics]\nlegacy_mul = 1\n").as_deref(),
            Some("data")
        );
        assert_eq!(
            explicit("[graphics]\nlegacy_mul = 0\nlegacy_mul = invalid\n").as_deref(),
            Some("exact")
        );
        assert_eq!(
            explicit("[graphics]\nlegacy_mul = exact\nlegacy_mul = default\n"),
            None
        );
        assert_eq!(explicit("[startup]\nlegacy_mul = exact\n"), None);
    }
}
