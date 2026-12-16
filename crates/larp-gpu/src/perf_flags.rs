//! Perf optimization kill switches (`LARP_OPT_*`, on by default; `=0` or `=off` disables).

use std::sync::OnceLock;

#[inline]
pub(crate) fn env_bool(cell: &OnceLock<bool>, var: &str, label: &str) -> bool {
    *cell.get_or_init(|| {
        let on = flag_on(larp_core::startup::read_os(var).as_deref());
        tracing::info!(on, "perf: {label} ({var})");
        on
    })
}

/// Whether a flag's value leaves its optimization on: unset, or anything but
/// `0` / `off`. The value is trimmed first: `set opt_copy_batch=0 ` in a
/// `.cmd` keeps the space, and the switch must still turn the path off.
fn flag_on(value: Option<&std::ffi::OsStr>) -> bool {
    value
        .and_then(|v| v.to_str())
        .map(str::trim)
        .is_none_or(|v| v != "0" && !v.eq_ignore_ascii_case("off"))
}

#[inline]
pub(crate) fn opt_copy_batch() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool(&ON, "opt_copy_batch", "copy-upload batching & coalescing")
}

#[inline]
pub(crate) fn opt_release_held() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool(
        &ON,
        "opt_release_held",
        "non-blocking release_held + run coalescing + COM reaper",
    )
}

/// `card_const_pool` / `LARP_CARD_CONST_POOL`: a list's card-side constants buffer goes back to a shared spare pool
/// at its reset instead of staying with the list (`crate::host::CARD_CONST_SPARE`; from VODKA 0.7.2's `CardConstPool`).
#[inline]
pub(crate) fn card_const_pool() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = flag_on(
            larp_core::startup::read_os("card_const_pool")
                .or_else(|| std::env::var_os("LARP_CARD_CONST_POOL"))
                .as_deref(),
        );
        tracing::info!(on, "perf: list constant buffers pooled across lists (card_const_pool)");
        on
    })
}

#[cfg(test)]
mod tests {
    use super::flag_on;
    use std::ffi::OsStr;

    #[test]
    fn unset_or_other_values_leave_the_optimization_on() {
        assert!(flag_on(None));
        assert!(flag_on(Some(OsStr::new("1"))));
        assert!(flag_on(Some(OsStr::new("on"))));
        assert!(flag_on(Some(OsStr::new(""))));
    }

    #[test]
    fn zero_or_off_turn_it_off_even_with_spaces() {
        for v in ["0", "off", "OFF", "Off", "0 ", " 0", "off ", "\t0\r\n"] {
            assert!(
                !flag_on(Some(OsStr::new(v))),
                "{v:?} should turn the flag off"
            );
        }
    }
}
