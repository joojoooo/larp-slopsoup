//! The process's DPI awareness, declared before any window is made.
//!
//! A program that declares nothing is DPI-unaware: Windows tells it 96 DPI
//! and a desktop scaled to match, and stretches its windows by the
//! display's scale. At 200% every window size it sets is two physical
//! pixels per unit, and no window can be an odd number of physical pixels
//! tall. Per-monitor aware (v2), every size, place and cursor position is in
//! physical pixels, as Windows' own "Override high DPI scaling: Application"
//! makes it.
//!
//! `dpi_scaled` (a switch word): declare nothing and leave the
//! windows to Windows' scaling, as before.

/// `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`.
const PER_MONITOR_V2: isize = -4;

#[link(name = "user32")]
unsafe extern "system" {
    fn SetProcessDpiAwarenessContext(context: isize) -> i32;
}

/// First thing in `main`, before the host or the title makes a window.
pub fn declare() {
    if larp_core::switch::on("dpi_scaled") {
        tracing::info!("display: dpi_scaled, windows are left to Windows' DPI scaling");
        return;
    }
    // SAFETY: a plain call with a documented constant.
    if unsafe { SetProcessDpiAwarenessContext(PER_MONITOR_V2) } != 0 {
        tracing::info!("display: the process is per-monitor DPI aware (v2); window sizes are physical pixels");
    } else {
        // Already declared (a compatibility override or a manifest), or
        // a Windows before 10 1703.
        tracing::debug!(
            error = %std::io::Error::last_os_error(),
            "display: the process's DPI awareness is not changed"
        );
    }
}

#[cfg(test)]
mod tests {
    //! A process's awareness is set once and for good, and the test
    //! harness runs every test of this program in one process, so each
    //! case is run in a process of its own: this test program again,
    //! running only [`probe`].

    use std::process::Command;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetThreadDpiAwarenessContext() -> isize;
        fn GetAwarenessFromDpiAwarenessContext(context: isize) -> i32;
    }

    /// Set in the child process only.
    const PROBE: &str = "LARP_DPI_TEST_PROBE";
    /// `DPI_AWARENESS_UNAWARE`.
    const UNAWARE: i32 = 0;
    /// `DPI_AWARENESS_PER_MONITOR_AWARE`.
    const PER_MONITOR: i32 = 2;

    /// In the child: declares, then says the awareness a new thread has
    /// (one that sets no context of its own has the process's). Elsewhere
    /// it does nothing.
    #[test]
    fn probe() {
        let Some(settings) = std::env::var_os(PROBE) else {
            return;
        };
        larp_core::startup::initialize(settings.into()).unwrap();
        super::declare();
        let awareness = std::thread::spawn(|| {
            // SAFETY: inspects the current thread's context only.
            unsafe { GetAwarenessFromDpiAwarenessContext(GetThreadDpiAwarenessContext()) }
        })
        .join()
        .unwrap();
        println!("awareness={awareness};");
    }

    /// The awareness [`probe`] reports in a new process with a settings file.
    fn awareness_in_a_new_process(scaled: Option<&str>) -> i32 {
        let path = std::env::temp_dir().join(format!(
            "larp-dpi-{}-{}.ini", std::process::id(), scaled.unwrap_or("default")
        ));
        std::fs::write(&path, format!("[startup]\ndpi_scaled = {}\n", scaled.unwrap_or("default"))).unwrap();
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args([
                "dpi::tests::probe",
                "--exact",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(PROBE, &path);
        let out = command.output().unwrap();
        std::fs::remove_file(path).unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "the probe failed: {said}");
        said.split("awareness=")
            .nth(1)
            .and_then(|rest| rest.split(';').next())
            .and_then(|n| n.trim().parse().ok())
            .unwrap_or_else(|| panic!("the probe ran but said nothing: {said}"))
    }

    #[test]
    fn a_new_thread_after_declaring_is_per_monitor_aware() {
        assert_eq!(awareness_in_a_new_process(None), PER_MONITOR);
    }

    #[test]
    fn under_larp_dpi_scaled_the_process_stays_unaware() {
        assert_eq!(awareness_in_a_new_process(Some("1")), UNAWARE);
    }

    #[test]
    fn larp_dpi_scaled_off_still_declares() {
        assert_eq!(awareness_in_a_new_process(Some("0")), PER_MONITOR);
    }
}
