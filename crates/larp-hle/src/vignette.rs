//! Temporarily neutralizes the timecycle vignette and screen gradient inputs
//! while game build 1.0.2.1 builds its post-processing settings.

use std::ops::Range;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

const BUILD_1_0_2_1: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const BUILD_CALL_SITE: usize = 0x0162_dda4;
const BUILDER: usize = 0x0162_ddb0;
const TIMECYCLE_VALUES: usize = 0x0ab4_8d40;
const VIGNETTE_TABLES: [usize; 2] = [0x0765_9a80, 0x0765_9b90];

// Float bits preserve the game's exact values when restoring them.
const NEUTRAL_VALUES: [(Range<usize>, u32); 5] = [
    (0x2e5..0x2e6, 0.0f32.to_bits()), // Vignette intensity
    (0x2af..0x2b8, 1.0f32.to_bits()), // Vertical gradient colors
    (0x2bb..0x2c1, 1.0f32.to_bits()), // Vertical gradient factors
    (0x2c5..0x2ce, 1.0f32.to_bits()), // Horizontal gradient colors
    (0x2d1..0x2d7, 1.0f32.to_bits()), // Horizontal gradient factors
];

static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static DISABLED: AtomicBool = AtomicBool::new(false);
static BUILD_LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn set_disabled(disabled: bool) {
    DISABLED.store(disabled, Ordering::Relaxed);
}

pub(crate) fn available() -> bool {
    IMAGE_BASE.load(Ordering::Acquire) != 0
}

/// Installs the hook only on the exact build whose code and data offsets were checked.
///
/// # Safety
/// `base` is the mapped title image for `blake3_hex`, and title code has not started yet.
pub unsafe fn install(blake3_hex: &str, base: usize) {
    if !blake3_hex.eq_ignore_ascii_case(BUILD_1_0_2_1) {
        return;
    }
    // The title's task calls the no-argument builder, then returns true.
    // SAFETY: the exact image was checked above, and call_site verifies the original bytes.
    let result = unsafe {
        larp_loader::call_site(
            base + BUILD_CALL_SITE,
            &[0xe8, 0x07, 0, 0, 0],
            build_postfx as *const () as usize,
        )
    };
    match result {
        Ok(()) => IMAGE_BASE.store(base, Ordering::Release),
        Err(error) => tracing::warn!(%error, "vignette: post-processing hook unavailable"),
    }
}

unsafe extern "system" fn build_postfx() {
    let base = IMAGE_BASE.load(Ordering::Acquire);
    // SAFETY: install verified the build and the call site for this no-argument builder.
    let build: unsafe extern "system" fn() = unsafe { std::mem::transmute(base + BUILDER) };
    // Serialize calls through this site so an overlapping frame cannot see temporary inputs.
    let _guard = BUILD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: the checked build has a builder here and writable inputs at these offsets.
    unsafe {
        if DISABLED.load(Ordering::Relaxed) {
            let values = (base + TIMECYCLE_VALUES) as *mut u32;
            let tables = VIGNETTE_TABLES.map(|offset| (base + offset) as *mut u8);
            without_vignette(values, tables, || build());
        } else {
            build();
        }
    }
}

// A table holds four 0x40-byte entries at +0x10. The builder reads the
// enabled field (+0x18) and strength (+0x30) from each entry.
type VignetteFields = [(u64, u32); 4];

/// # Safety
/// `table` is an aligned, writable vignette table covering 0x110 bytes.
unsafe fn replace_table(table: *mut u8, mut fields: VignetteFields) -> VignetteFields {
    for (index, (enabled, strength)) in fields.iter_mut().enumerate() {
        // SAFETY: the caller's table contains the entry and both aligned fields.
        unsafe {
            let entry = table.add(0x10 + index * 0x40);
            *enabled = entry.add(0x18).cast::<u64>().replace(*enabled);
            *strength = entry.add(0x30).cast::<u32>().replace(*strength);
        }
    }
    fields
}

/// # Safety
/// `values` contains every index in `NEUTRAL_VALUES` and both pointers in
/// `tables` are writable vignette tables. The builder returns normally.
unsafe fn without_vignette(values: *mut u32, tables: [*mut u8; 2], build: impl FnOnce()) {
    let indices = || {
        NEUTRAL_VALUES
            .into_iter()
            .flat_map(|(range, value)| range.map(move |index| (index, value)))
    };
    let mut saved_values = [0; 31];
    // SAFETY: these are the inputs the caller supplied for the duration of this call.
    unsafe {
        for (saved, (index, neutral)) in saved_values.iter_mut().zip(indices()) {
            *saved = values.add(index).replace(neutral);
        }
        let saved_tables = tables.map(|table| replace_table(table, [(0, 0); 4]));
        build();
        for ((index, _), saved) in indices().zip(saved_values) {
            values.add(index).write(saved);
        }
        for (table, saved) in tables.into_iter().zip(saved_tables) {
            replace_table(table, saved);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builder_sees_neutral_inputs_and_next_frame_gets_the_originals() {
        let mut values = [0x7fc0_0001; 0x2e6];
        let before = values;
        let mut tables = [
            [0x1234_5678_9abc_def0u64; 0x110 / 8],
            [0xfedc_ba98_7654_3210u64; 0x110 / 8],
        ];
        let tables_before = tables;
        let [first, second] = &mut tables;
        let table_ptrs = [
            first.as_mut_ptr().cast::<u8>(),
            second.as_mut_ptr().cast::<u8>(),
        ];
        let values_ptr = values.as_mut_ptr();

        // SAFETY: the arrays contain all the values and the two aligned tables.
        unsafe {
            without_vignette(values_ptr, table_ptrs, || {
                let active = std::slice::from_raw_parts(values_ptr, before.len());
                assert_eq!(active[0x2e5], 0);
                assert_eq!(
                    active
                        .iter()
                        .filter(|&&value| value == 1.0f32.to_bits())
                        .count(),
                    30
                );
                assert_eq!(
                    active
                        .iter()
                        .zip(before)
                        .filter(|&(value, was)| *value != was)
                        .count(),
                    31
                );
                for (table, original) in table_ptrs.into_iter().zip(tables_before) {
                    for index in 0..4 {
                        let entry = table.add(0x10 + index * 0x40);
                        assert_eq!(entry.add(0x18).cast::<u64>().read(), 0);
                        assert_eq!(entry.add(0x30).cast::<u32>().read(), 0);
                        assert_eq!(entry.cast::<u64>().read(), original[0]);
                    }
                }
            });
        }
        assert_eq!(values, before);
        assert_eq!(tables, tables_before);
    }
}
