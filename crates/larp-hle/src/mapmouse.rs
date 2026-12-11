//! Mouse wheel zoom through the title's emulated triggers, adapted from CNF #1580.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use larp_loader::callhook::{Before, Regs, hook_entry};

const MAP_UPDATE: usize = 0x0232_2ea0;
const MAP_UNBIND: usize = 0x0232_2a20;
const MAP_DESTRUCTOR: usize = 0x0232_2dc0;
const UPDATE_TIMEOUT: Duration = Duration::from_millis(250);
const TRIGGER_HOLD: Duration = Duration::from_millis(60);

#[derive(Default)]
struct Map {
    handler: usize,
    updated: Option<Instant>,
    trigger: [Option<Instant>; 2],
}

static ENABLED: AtomicBool = AtomicBool::new(false);
static MAP: Mutex<Map> = Mutex::new(Map { handler: 0, updated: None, trigger: [None; 2] });

fn map() -> std::sync::MutexGuard<'static, Map> {
    MAP.lock().unwrap_or_else(|e| e.into_inner())
}

unsafe extern "C" fn updated(regs: *mut Regs) {
    // SAFETY: the title's saved first argument from the existing entry-hook thunk.
    let handler = unsafe { (*regs).rcx as usize };
    let mut map = map();
    if map.handler != handler {
        map.trigger = [None; 2];
        map.handler = handler;
    }
    map.updated = Some(Instant::now());
}

unsafe extern "C" fn closed(regs: *mut Regs) {
    // SAFETY: the same title handler passed to its unbind or destructor method.
    let handler = unsafe { (*regs).rcx as usize };
    let mut map = map();
    if map.handler == handler {
        *map = Map::default();
    }
}

fn active(map: &Map) -> bool {
    map.updated.is_some_and(|updated| updated.elapsed() < UPDATE_TIMEOUT)
}

pub(crate) fn wheel(wparam: usize) -> bool {
    if !ENABLED.load(Ordering::Relaxed) || crate::settings::is_open() {
        return false;
    }
    let mut map = map();
    if !active(&map) {
        return false;
    }
    let delta = i32::from((wparam >> 16) as i16);
    let invert = larp_core::startup::read("map_wheel_invert").is_ok_and(|v| v.trim() == "1");
    if delta != 0 {
        map.trigger[usize::from((delta > 0) != invert)] = Some(Instant::now());
    }
    true
}

pub(crate) fn input() -> (bool, [bool; 2]) {
    if !ENABLED.load(Ordering::Relaxed) {
        return (false, [false; 2]);
    }
    let map = map();
    let open = active(&map);
    (open, map.trigger.map(|at| open && at.is_some_and(|at| at.elapsed() < TRIGGER_HOLD)))
}

pub(crate) fn release() {
    if ENABLED.load(Ordering::Relaxed) {
        map().trigger = [None; 2];
    }
}

/// Installs only the map activity hooks needed for wheel mode.
///
/// # Safety
/// `base` is the identified Xbox Series master image, mapped and not yet executing.
pub unsafe fn install(base: usize) {
    if !larp_core::startup::read("map_mouse").is_ok_and(|v| v.trim().eq_ignore_ascii_case("wheel")) {
        return;
    }
    let hooks: [(usize, &[u8], Before); 3] = [
        (MAP_UNBIND, &[0x56, 0x48, 0x83, 0xec, 0x20], closed),
        (MAP_DESTRUCTOR, &[0x56, 0x57, 0x48, 0x83, 0xec, 0x28], closed),
        (MAP_UPDATE, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54], updated),
    ];
    for (rva, bytes, callback) in hooks {
        // SAFETY: the caller identified the image, and the loader checks the prologue before patching.
        if let Err(error) = unsafe { hook_entry(base + rva, bytes, callback) } {
            tracing::warn!(%error, "map mouse: wheel zoom hooks unavailable");
            return;
        }
    }
    ENABLED.store(true, Ordering::Relaxed);
}
