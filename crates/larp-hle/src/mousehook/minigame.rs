//! Reads the title's right-stick puzzle context, based on GreedTV92's
//! CNF-Mouse-Keyboard (GPL-3.0), commit 004fe3a.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use larp_loader::callhook::{self, Regs};

use super::{bytes, mnk, mouse, ptr_ok};

const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const INPUT_UPDATE: usize = 0x0223_2ff0;
const INPUT_UPDATE_PROLOGUE: [u8; 6] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x48];
const LOCK: usize = 0x4b40;
const UNLOCK: usize = 0x04d9_dab0;
const SYSTEM_LOCK: usize = 0x0ab7_7b98;
const CONTROLS: usize = 0x0ab7_7bd4;
const SOURCE_MAP: usize = 0x0ab7_7e80;
const CONTROL_SIZE: usize = 0x160;
const CONTROL_HASH: usize = 0x128;
const PUZZLE_ACTIONS: [u32; 9] = [
    0xbd20_44f6,
    0x1aaa_e62a, // Hotwire and lockpick
    0x8ca2_e22a,
    0xbba2_a415, // Single-stick lockpick
    0x4fd4_e558,
    0x95f2_f193, // Fishing
    0x64d0_4418, // Fishing down-only axis
    0x39ce_21f8,
    0x4b91_c57f, // Rotate right stick
];

static BASE: AtomicUsize = AtomicUsize::new(0);
static ACTIVE: AtomicBool = AtomicBool::new(false);

pub(crate) fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// The caller provides the mapped image before any title thread starts.
pub(super) unsafe fn install(hash: &str, base: usize) {
    if !hash.eq_ignore_ascii_case(BUILD) {
        return;
    }
    if bytes(base, LOCK, 6) != [0x41, 0x57, 0x41, 0x56, 0x56, 0x57]
        || bytes(base, UNLOCK, 6) != [0x48, 0x8b, 0x01, 0xff, 0x49, 0x10]
    {
        tracing::warn!("puzzle mouse: control lock functions differ");
        return;
    }
    BASE.store(base, Ordering::Release);
    // SAFETY: the known image is still idle. The hook checks the update prologue.
    match unsafe { callhook::hook_entry(base + INPUT_UPDATE, &INPUT_UPDATE_PROLOGUE, input_update) }
    {
        Ok(()) => tracing::info!("puzzle mouse: installed automatic right-stick input"),
        Err(e) => {
            BASE.store(0, Ordering::Release);
            tracing::warn!(error = %e, "puzzle mouse: could not hook the input update");
        }
    }
}

unsafe extern "C" fn input_update(_: *mut Regs) {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 || !(mouse::mouse_captured() || mnk::mouse_captured()) {
        ACTIVE.store(false, Ordering::Relaxed);
        return;
    }
    // SAFETY: verified title and function prologues, on the title's input
    // update thread. Hold the game's lock while reading its mapping tables.
    let active = unsafe {
        let lock: extern "win64" fn(usize) = std::mem::transmute(base + LOCK);
        let unlock: extern "win64" fn(usize) = std::mem::transmute(base + UNLOCK);
        lock(base + SYSTEM_LOCK);
        let active = scan(base);
        unlock(base + SYSTEM_LOCK);
        active
    };
    if ACTIVE.swap(active, Ordering::Relaxed) != active {
        tracing::debug!(active, "puzzle mouse: right-stick context changed");
    }
}

/// Reads a value from a verified title table while holding its lock.
unsafe fn read<T: Copy>(address: usize) -> T {
    unsafe { (address as *const T).read_unaligned() }
}

unsafe fn scan(base: usize) -> bool {
    unsafe {
        let count = read::<u32>(base + CONTROLS) as usize;
        let controls = read::<usize>(base + CONTROLS + 4);
        let groups = (read::<u32>(base + SOURCE_MAP) & 0x0fff_ffff) as usize;
        let map = read::<usize>(base + SOURCE_MAP + 8);
        if count == 0
            || count >= 100_000
            || groups == 0
            || groups >= 4096
            || !ptr_ok(controls as u64)
            || !ptr_ok(map as u64)
        {
            return false;
        }
        for group in 0..groups {
            let bucket = map + group * 0x790;
            for slot in 0..16 {
                let record = bucket + 0x10 + slot * 0x78;
                if read::<u8>(bucket + slot) >= 0x80
                    || !matches!(read::<u32>(record), 0x3012 | 0x3013)
                // Right-stick X/Y
                {
                    continue;
                }
                for offset in [0x0c, 0x1c] {
                    let len = read::<u32>(record + offset) as usize;
                    let list = read::<usize>(record + offset + 4);
                    if len > 256 || !ptr_ok(list as u64) {
                        continue;
                    }
                    for index in 0..len {
                        let mapping = read::<usize>(list + index * 8);
                        if !ptr_ok(mapping as u64) || read::<u8>(mapping + 0x41) != 1 {
                            continue;
                        }
                        let control = read::<u16>(mapping + 0x18) as usize;
                        if control < count
                            && PUZZLE_ACTIONS.contains(&read::<u32>(
                                controls + control * CONTROL_SIZE + CONTROL_HASH,
                            ))
                        {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }
}
