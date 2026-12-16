//! Native mod DLL/ASI loader, trainer loaders, and MFG Unlocker loader for `larp`.
//!
//! - `mfg_unlocker=1` or `mfg_unlocker_dll=<path>`: loads MFG Unlocker (`winmm.dll`)
//!   before the D3D12 device or Streamline initializes, unlocking DLSS Frame Generation / MFG
//!   on RTX 30-series GPUs.
//! - Built-in `mods\` loader: loads every `.dll` / `.asi` directly inside `<larp-root>\mods`,
//!   `<exe-dir>\mods`, and `%LOCALAPPDATA%\larp\mods` (deduplicated by filename). Subdirectories
//!   such as `<exe-dir>\mods\worldsmith` and `<exe-dir>\mods\kerosene` are skipped by the generic
//!   loader and are started explicitly by their F10 toggles. Set `no_mods=1` to disable.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

fn mod_dir_from_exe(exe: &Path, name: &str) -> PathBuf {
    exe.with_file_name("mods").join(name)
}

#[cfg(windows)]
fn mod_dir(name: &str) -> anyhow::Result<PathBuf> {
    use anyhow::Context;

    let exe = std::env::current_exe().context("locating larp.exe")?;
    Ok(mod_dir_from_exe(&exe, name))
}

/// Starts the optional WorldSmith core from `bin\mods\worldsmith\` beside `larp.exe`.
#[cfg(windows)]
pub fn start_worldsmith() -> anyhow::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    use anyhow::{Context, bail};
    use windows_sys::Win32::Foundation::FreeLibrary;
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };

    let data = mod_dir("worldsmith")?;
    let dll = data.join("worldsmith_core.dll");
    if !dll.is_file() {
        bail!("WorldSmith core missing at {}", dll.display());
    }
    larp_core::ensure_outside_repo(&data)?;
    let path: Vec<u16> = dll.as_os_str().encode_wide().chain(Some(0)).collect();
    let data: Vec<u16> = data.as_os_str().encode_wide().chain(Some(0)).collect();

    // SAFETY: The DLL path is absolute and NUL-terminated. Resolve its OS
    // dependencies from System32.
    let module = unsafe { LoadLibraryExW(path.as_ptr(), ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if module.is_null() {
        return Err(std::io::Error::last_os_error()).with_context(|| format!("loading {}", dll.display()));
    }
    // SAFETY: module is loaded and the name is NUL-terminated.
    let Some(start) = (unsafe { GetProcAddress(module, c"ws_start".as_ptr().cast()) }) else {
        unsafe { FreeLibrary(module) };
        bail!("{} does not export ws_start", dll.display());
    };
    // SAFETY: This is WorldSmith's exported C ABI. It copies the UTF-16 path
    // before returning. Keep the module loaded while its worker and hooks run.
    let start: unsafe extern "C" fn(*const u16) -> i32 = unsafe { std::mem::transmute(start) };
    if unsafe { start(data.as_ptr()) } == 0 {
        unsafe { FreeLibrary(module) };
        bail!("{} refused to start", dll.display());
    }
    println!("WorldSmith     started (F8 opens the story-mode menu)");
    Ok(())
}

#[cfg(not(windows))]
pub fn start_worldsmith() -> anyhow::Result<()> {
    anyhow::bail!("WorldSmith requires Windows x64")
}

/// Starts the Larp build of ViceHook from `bin\mods\kerosene\` beside `larp.exe`,
/// which loads the Kerosene trainer beside it.
#[cfg(windows)]
pub fn start_kerosene(image_base: usize) -> anyhow::Result<()> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    use anyhow::{Context, bail};
    use windows_sys::Win32::Foundation::FreeLibrary;
    use windows_sys::Win32::System::LibraryLoader::{
        GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };

    let dir = mod_dir("kerosene")?;
    let hook = dir.join("larp_kerosene_hook.dll");
    let trainer = dir.join("Kerosene.asi");
    for path in [&hook, &trainer] {
        if !path.is_file() {
            bail!("Kerosene file missing at {}", path.display());
        }
        larp_core::ensure_outside_repo(path)?;
    }
    larp_core::ensure_outside_repo(&dir.join("Kerosene"))?;

    for name in ["ViceHook.dll", "larp_kerosene_hook.dll"] {
        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        // SAFETY: wide is NUL-terminated. Avoid running two script hooks in one process.
        if !unsafe { GetModuleHandleW(wide.as_ptr()) }.is_null() {
            bail!("{name} is already loaded");
        }
    }
    let path: Vec<u16> = hook.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: path is absolute and NUL-terminated. The build has only system dependencies.
    let module = unsafe { LoadLibraryExW(path.as_ptr(), ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if module.is_null() {
        return Err(std::io::Error::last_os_error()).with_context(|| format!("loading {}", hook.display()));
    }
    // SAFETY: module is loaded and the name is NUL-terminated.
    let Some(start) = (unsafe { GetProcAddress(module, c"vh_start_larp".as_ptr().cast()) }) else {
        unsafe { FreeLibrary(module) };
        bail!("{} does not export vh_start_larp", hook.display());
    };
    let start: unsafe extern "C" fn(*mut c_void) -> i32 = unsafe { std::mem::transmute(start) };
    // SAFETY: run passes the identified, mapped title image before its main thread starts.
    // ViceHook rolls back failed startup. Retain the module for the lifetime of a successful run.
    if unsafe { start(image_base as *mut c_void) } == 0 {
        unsafe { FreeLibrary(module) };
        bail!("ViceHook could not start Kerosene (see {} if present)", dir.join("ViceHook.log").display());
    }
    println!("Kerosene       started (F4 opens the story-mode menu)");
    Ok(())
}

#[cfg(not(windows))]
pub fn start_kerosene(_image_base: usize) -> anyhow::Result<()> {
    anyhow::bail!("Kerosene requires Windows x64")
}

static MFG_LOADED: AtomicBool = AtomicBool::new(false);

pub fn mfg_loaded() -> bool {
    MFG_LOADED.load(Ordering::Relaxed)
}

#[cfg(windows)]
fn load_library(path: &Path) -> Result<(), u32> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    // SAFETY: NUL-terminated UTF-16 path.
    let handle = unsafe { LoadLibraryW(wide.as_ptr()) };
    if handle.is_null() {
        Err(unsafe { GetLastError() })
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn load_library(_path: &Path) -> Result<(), u32> {
    Err(0)
}

fn find_mfg_dll() -> Option<PathBuf> {
    if let Some(explicit) = larp_core::startup::read_os("mfg_unlocker_dll")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
    {
        return Some(explicit);
    }
    let enabled = larp_core::startup::read("mfg_unlocker").is_ok_and(|v| v.trim() == "1");
    if !enabled {
        return None;
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(bin_dir) = exe.parent() {
            candidates.push(bin_dir.join("mfg").join("winmm.dll"));
            if let Some(root) = bin_dir.parent() {
                candidates.push(root.join("mfg").join("winmm.dll"));
            }
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        candidates.push(local.join("larp").join("mfg").join("winmm.dll"));
        candidates.push(local.join("darner").join("mfg").join("winmm.dll"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Loads MFG Unlocker before D3D12 / Streamline initialization when requested.
pub fn load_mfg() {
    let Some(dll) = find_mfg_dll() else {
        if larp_core::startup::read("mfg_unlocker").is_ok_and(|v| v.trim() == "1") {
            tracing::warn!(
                "mfg_unlocker=1 set, but winmm.dll was not found in mfg\\, %LOCALAPPDATA%\\larp\\mfg\\, or %LOCALAPPDATA%\\darner\\mfg\\"
            );
        }
        return;
    };
    match load_library(&dll) {
        Ok(()) => {
            MFG_LOADED.store(true, Ordering::Relaxed);
            tracing::info!(path = %dll.display(), "MFG Unlocker loaded (Backspace opens its menu)");
            eprintln!("MFG Unlocker loaded ({}). Backspace opens its menu.", dll.display());
        }
        Err(code) => {
            tracing::warn!(path = %dll.display(), error = code, "MFG Unlocker failed to load");
            eprintln!("MFG Unlocker did not load (Windows error {code}): running without it.");
        }
    }
}

/// Loads top-level `.dll` and `.asi` mods from `<larp-root>\mods`, `<exe-dir>\mods`, and `%LOCALAPPDATA%\larp\mods`.
pub fn load_mods() {
    if larp_core::startup::value("no_mods") == Some("1") {
        return;
    }
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(bin_dir) = exe.parent() {
            if let Some(root) = bin_dir.parent() {
                dirs.push(root.join("mods"));
            }
            dirs.push(bin_dir.join("mods"));
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        dirs.push(local.join("larp").join("mods"));
    }

    let mut seen_names: HashSet<String> = HashSet::new();
    let mut dlls: Vec<PathBuf> = Vec::new();

    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut found: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.extension().is_some_and(|ext| {
                        ext.eq_ignore_ascii_case("dll") || ext.eq_ignore_ascii_case("asi")
                    })
            })
            .collect();
        found.sort();
        for path in found {
            if let Some(file_name) = path.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()) {
                if seen_names.insert(file_name) {
                    dlls.push(path);
                }
            }
        }
    }

    for dll in dlls {
        let name = dll
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match load_library(&dll) {
            Ok(()) => {
                tracing::info!(mod_name = %name, path = %dll.display(), "mod loaded");
                eprintln!("Mod {name} loaded ({}).", dll.display());
            }
            Err(code) => {
                tracing::warn!(mod_name = %name, path = %dll.display(), error = code, "mod failed to load");
                eprintln!("Mod {name} did not load (Windows error {code}): running without it.");
            }
        }
    }
}
