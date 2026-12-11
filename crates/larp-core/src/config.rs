//! The location of the runtime settings, writable cache, and title data.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::policy::ensure_outside_repo;

mod ini;
mod settings_file;

pub use ini::{Ini, is_menu_section};
pub use settings_file::SettingsFile;

pub const LAUNCH_SECTION: &str = "launch";
pub const KEYBOARD_SECTION: &str = "keyboard_mouse";
pub const DARNER_SECTION: &str = "darner_bindings";
pub const STARTUP_SECTION: &str = "startup";

pub fn default_settings_path() -> Result<PathBuf> {
    let exe = std::env::current_exe().context("locating larp.exe")?;
    let bin = exe.parent().context("locating the program directory")?;
    let root = if bin
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("bin"))
    {
        bin.parent().unwrap_or(bin)
    } else {
        bin
    };
    Ok(root.join("settings.ini"))
}

pub fn sdk_folder(key: &str, subdir: &str) -> Result<PathBuf> {
    if let Some(path) = crate::startup::value(key) {
        return Ok(PathBuf::from(path));
    }
    let exe = std::env::current_exe().context("locating larp.exe")?;
    Ok(exe
        .parent()
        .context("locating the program directory")?
        .join(subdir))
}

pub fn settings_header(line: &str) -> Option<&str> {
    line.split([';', '#'])
        .next()?
        .trim()
        .strip_prefix('[')?
        .strip_suffix(']')
        .map(str::trim)
}
#[derive(Debug, Default, Clone)]
pub struct Config {
    /// The user's dump of the title.
    pub game_dir: Option<PathBuf>,
    /// Root for all derived data. Always outside the
    /// repository.
    pub cache_dir: PathBuf,
    /// What titles write and must keep, persistent local storage.
    /// Never inside the cache, which may be deleted at
    /// any time.
    pub data_dir: PathBuf,
}

impl Config {
    /// Resolves relative paths against the location of settings.ini.
    pub fn load() -> Result<Self> {
        let file = crate::startup::file()
            .map(Path::to_owned)
            .map_or_else(default_settings_path, Ok)?;
        let root = file.parent().context("locating the settings directory")?;
        let path = |key| crate::startup::value(key).map(|name| root.join(name.trim_matches('"')));
        Ok(Config {
            game_dir: path("game_dir"),
            cache_dir: path("cache_dir").unwrap_or_else(|| root.join("cache")),
            data_dir: path("data_dir").unwrap_or_else(|| root.join("data")),
        })
    }

    /// Returns `<cache>/<sub>`, creating it, after checking that it is outside the source tree.
    pub fn cache_subdir(&self, sub: &str) -> Result<PathBuf> {
        subdir(&self.cache_dir, sub)
    }

    /// Returns `<data>/<sub>`, creating it, after checking that it is outside the source tree.
    pub fn data_subdir(&self, sub: &str) -> Result<PathBuf> {
        subdir(&self.data_dir, sub)
    }
}

fn subdir(root: &Path, sub: &str) -> Result<PathBuf> {
    let dir = root.join(sub);
    ensure_outside_repo(&dir)?;
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    Ok(dir)
}
