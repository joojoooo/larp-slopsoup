//! The title's life cycle. A console title is never told it is closing:
//! quitting it or launching a new game first suspends it (its suspend
//! routines run, and it has a second to save) and then ends the process.
//! Closing the title's window does the same here; a new launch then starts
//! `larp` again, which waits for this process to be gone.
#![allow(non_snake_case)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]
#![allow(clippy::too_many_arguments)]

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows_sys::Win32::UI::WindowsAndMessaging::{self as wm, HMENU};
use windows_sys::core::{PCSTR, PCWSTR, w};

use crate::{HleModule, hle_export};

type Routine = extern "system" fn(quiesced: u8, context: *mut c_void);

/// Registration id, routine and context of each suspend routine.
static ROUTINES: Mutex<Vec<(usize, Routine, usize)>> = Mutex::new(Vec::new());

fn routines() -> MutexGuard<'static, Vec<(usize, Routine, usize)>> {
    ROUTINES.lock().unwrap_or_else(|e| e.into_inner())
}

/// How long the console lets suspend routines run before it ends the title.
const SUSPEND_DEADLINE: Duration = Duration::from_secs(1);

const ERROR_INVALID_PARAMETER: u32 = 87;

pub extern "system" fn RegisterAppStateChangeNotification(
    routine: Option<Routine>,
    context: *mut c_void,
    registration: *mut usize,
) -> u32 {
    let Some(routine) = routine else {
        return ERROR_INVALID_PARAMETER;
    };
    if registration.is_null() {
        return ERROR_INVALID_PARAMETER;
    }
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    routines().push((id, routine, context as usize));
    // SAFETY: checked non-null; the title passes room for its registration.
    unsafe { registration.write(id) };
    0
}

pub extern "system" fn UnregisterAppStateChangeNotification(registration: usize) {
    routines().retain(|&(id, ..)| id != registration);
}

/// The window procedure a title window had before ours.
const TITLE_PROC: PCWSTR = w!("larp.wndproc");

pub extern "system" fn CreateWindowExW(
    ex_style: u32,
    class: PCWSTR,
    name: PCWSTR,
    style: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    parent: HWND,
    menu: HMENU,
    instance: HINSTANCE,
    param: *const c_void,
) -> HWND {
    let (x, y, width, height) = fit(parent, x, y, width, height);
    // SAFETY: the title's own arguments, forwarded (the size fitted).
    let hwnd = unsafe {
        wm::CreateWindowExW(
            ex_style, class, name, style, x, y, width, height, parent, menu, instance, param,
        )
    };
    hook(hwnd);
    hwnd
}

/// See [`CreateWindowExW`].
pub extern "system" fn CreateWindowExA(
    ex_style: u32,
    class: PCSTR,
    name: PCSTR,
    style: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    parent: HWND,
    menu: HMENU,
    instance: HINSTANCE,
    param: *const c_void,
) -> HWND {
    let (x, y, width, height) = fit(parent, x, y, width, height);
    // SAFETY: the title's own arguments, forwarded (the size fitted).
    let hwnd = unsafe {
        wm::CreateWindowExA(
            ex_style, class, name, style, x, y, width, height, parent, menu, instance, param,
        )
    };
    hook(hwnd);
    hwnd
}

/// A console title sizes its window to its render target (
/// the title: 3840x2160 on a Series X), which can exceed the host's screen.
/// A top-level window larger than the work area is shrunk to fit, keeping
/// its proportions, and centred; what it shows is scaled to it (the swap
/// chain stretches).
fn fit(parent: HWND, x: i32, y: i32, width: i32, height: i32) -> (i32, i32, i32, i32) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetDpiForSystem() -> u32;
    }
    let (width, height) = if parent.is_null() {
        // SAFETY: no arguments.
        scaled_for(unsafe { GetDpiForSystem() }, width, height)
    } else {
        (width, height)
    };
    let mut area = RECT::default();
    // SAFETY: `area` receives the primary monitor's work area.
    let known =
        unsafe { wm::SystemParametersInfoW(wm::SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0) };
    let fitted = fit_into(&area, width, height);
    if !parent.is_null() || known == 0 || fitted == (width, height) {
        return (x, y, width, height);
    }
    tracing::debug!(width, height, to = ?fitted, "title window: fitted to the screen");
    let (w, h) = fitted;
    let left = area.left + (area.right - area.left - w) / 2;
    let top = area.top + (area.bottom - area.top - h) / 2;
    (left, top, w, h)
}

/// `width` x `height` at `dpi` (96 is 100%), rounded; unchanged at 96 or
/// below, or if either is `CW_USEDEFAULT` (or not positive).
fn scaled_for(dpi: u32, width: i32, height: i32) -> (i32, i32) {
    if dpi <= 96 || width <= 0 || height <= 0 {
        return (width, height);
    }
    let scale =
        |side: i32| ((i64::from(side) * i64::from(dpi) + 48) / 96).min(i64::from(i32::MAX)) as i32;
    (scale(width), scale(height))
}

/// `width` x `height` scaled down to fit `area`, or unchanged if it fits
/// (or is `CW_USEDEFAULT`).
fn fit_into(area: &RECT, width: i32, height: i32) -> (i32, i32) {
    let (aw, ah) = (area.right - area.left, area.bottom - area.top);
    if width <= 0 || height <= 0 || aw <= 0 || ah <= 0 || (width <= aw && height <= ah) {
        return (width, height);
    }
    let scale = f64::min(
        f64::from(aw) / f64::from(width),
        f64::from(ah) / f64::from(height),
    );
    (
        (f64::from(width) * scale) as i32,
        (f64::from(height) * scale) as i32,
    )
}

/// Puts our procedure in front of the title's.
fn hook(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    // SAFETY: a window this thread just created. The title's procedure is
    // stored before ours can run.
    unsafe {
        let title = wm::GetWindowLongPtrW(hwnd, wm::GWLP_WNDPROC);
        wm::SetPropW(hwnd, TITLE_PROC, title as *mut c_void);
        wm::SetWindowLongPtrW(hwnd, wm::GWLP_WNDPROC, window_proc as *const () as isize);
        let brush = wm::GetClassLongPtrW(hwnd, wm::GCLP_HBRBACKGROUND);
        tracing::info!(
            brush = format_args!("{brush:#x}"),
            "title window: its class's background brush (erased black instead)"
        );
    }
    super::theme::apply(hwnd);
    super::gameinput::mnk::register_raw_mouse(hwnd);
}

/// Mouse and keyboard's share of the window's messages
/// (`super::gameinput::mnk`): `Some` answers the message, the title does not see it.
fn mouse_and_keyboard(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    use super::gameinput::mnk;
    if !mnk::enabled() {
        return None;
    }
    match message {
        wm::WM_INPUT if mnk::mouse_captured() => {
            mnk::on_raw_input(lparam);
            return Some(0);
        }
        wm::WM_SETCURSOR if mnk::native_mouse_enabled() && (lparam & 0xffff) == wm::HTCLIENT as isize
            && unsafe { wm::GetForegroundWindow() == hwnd } => {
            // SAFETY: plain cursor calls on the window's thread.
            unsafe {
                wm::SetCursor(if mnk::mouse_captured() {
                    std::ptr::null_mut()
                } else {
                    wm::LoadCursorW(std::ptr::null_mut(), wm::IDC_ARROW)
                });
            }
            return Some(1);
        }
        wm::WM_LBUTTONDOWN | wm::WM_LBUTTONUP | wm::WM_RBUTTONDOWN | wm::WM_RBUTTONUP | wm::WM_MBUTTONDOWN
        | wm::WM_MBUTTONUP => {
            if mnk::on_button(message) {
                return Some(0);
            }
        }
        wm::WM_KILLFOCUS | wm::WM_NCDESTROY => mnk::on_focus_lost(),
        wm::WM_ACTIVATE if wparam & 0xffff == wm::WA_INACTIVE as usize => mnk::on_focus_lost(),
        wm::WM_MOVE | wm::WM_SIZE => mnk::refresh_cursor_clip(hwnd),
        wm::WM_KEYDOWN if (lparam & (1 << 30)) == 0 => match wparam as u32 {
            mnk::VK_TOGGLE => {
                mnk::toggle_capture();
                return Some(0);
            }
            mnk::VK_SENS_DOWN if mnk::native_mouse_enabled() => {
                mnk::adjust_mouse_sensitivity(1.0 / 1.15);
            }
            mnk::VK_SENS_UP if mnk::native_mouse_enabled() => {
                mnk::adjust_mouse_sensitivity(1.15);
            }
            _ => {}
        },
        _ => {}
    }
    None
}

extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // Both direct `WM_CLOSE` (`Process.CloseMainWindow`, `taskkill` without
    // `/F`) and system close commands can arrive for any hooked window. Only
    // a close addressed to the title's presentation window ends the title.
    let close_target = is_close_request(message, wparam) && larp_gpu::is_title_window(hwnd);
    if let Some(why) = close_request(message, wparam, close_target) {
        end_title(why, Box::new(|| {}));
        return 0;
    }
    // Alt or F10 puts a window into menu mode: the system runs a modal menu
    // loop on the thread that owns the window, which is the title's. The
    // title then stops (no frames, no input) until a key ends the loop, and
    // nothing shows it, since the window has no menu bar;
    // the title aborts itself about half a minute later. A console has no window
    // menu. The mouse still opens it from the title bar.
    if message == wm::WM_SYSCOMMAND && wparam & 0xFFF0 == wm::SC_KEYMENU as usize {
        return 0;
    }
    // Per-monitor aware (`apps/larp` `dpi`), a window is not resized by
    // Windows when it moves onto a monitor of another scale or its
    // monitor's scale changes: it is sent this with the size that keeps it
    // the same on screen. A framed window takes it; a borderless one
    // (Alt+Enter) is put back over its monitor, whose physical size a
    // scale change leaves as it is. A console title knows no such message.
    if message == wm::WM_DPICHANGED {
        if lparam != 0 && !larp_gpu::keep_borderless(hwnd) {
            // SAFETY: for this message `lparam` points to the suggested
            // rectangle; `hwnd` is the window being sent it.
            unsafe {
                let to = &*(lparam as *const RECT);
                wm::SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    to.left,
                    to.top,
                    to.right - to.left,
                    to.bottom - to.top,
                    wm::SWP_NOZORDER | wm::SWP_NOACTIVATE,
                );
            }
        }
        return 0;
    }
    // Alt+Enter is the layer's (a console title has no such key): the
    // window the picture is shown in becomes a borderless one over its
    // monitor, or goes back.
    if message == wm::WM_SETTINGCHANGE {
        super::theme::apply_for_setting(hwnd, lparam);
    }
    if larp_gpu::alt_enter(hwnd, message, wparam, lparam) {
        return 0;
    }
    // Never the title class's brush (often white) under the picture.
    if larp_gpu::erase_background(hwnd, message, wparam) {
        return 1;
    }
    // Darner's mouse and keyboard (`darner_mouse=1`) take the window's mouse and key messages
    // in place of the built-in mouse and keyboard, which then sees none of them.
    if let Some(answer) = mouse_and_keyboard(hwnd, message, wparam, lparam) {
        return answer;
    }
    if !super::gameinput::mnk::enabled() && super::gameinput::mouse::handle_window_message(hwnd, message, wparam, lparam) {
        return 0;
    }
    // SAFETY: `title` is the procedure saved by `hook`. Fall back to
    // `DefWindowProcW` if absent rather than calling `CallWindowProcW(NULL, ...)`.
    unsafe {
        let title = wm::GetPropW(hwnd, TITLE_PROC);
        if message == wm::WM_NCDESTROY {
            larp_gpu::window_destroyed(hwnd);
            wm::RemovePropW(hwnd, TITLE_PROC);
        }
        if title.is_null() {
            return wm::DefWindowProcW(hwnd, message, wparam, lparam);
        }
        let proc = std::mem::transmute::<*mut c_void, wm::WNDPROC>(title);
        if message == wm::WM_PAINT {
            return paint(hwnd, proc, wparam, lparam);
        }
        wm::CallWindowProcW(proc, hwnd, message, wparam, lparam)
    }
}

thread_local! {
    /// Set when the title passes a `WM_PAINT` on to the system's default
    /// procedure (our [`DefWindowProcA`] / [`DefWindowProcW`]), which
    /// paints it: the title answered it. Per thread, as a window's
    /// messages are.
    static PAINT_PASSED_ON: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The title's `DefWindowProcA` (its only way to paint: it imports no
/// `BeginPaint`, `ValidateRect` or `InvalidateRect`); notes a `WM_PAINT`
/// passed on for [`paint`].
pub extern "system" fn DefWindowProcA(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == wm::WM_PAINT {
        PAINT_PASSED_ON.set(true);
    }
    // SAFETY: the title's call, passed on as it is.
    unsafe { wm::DefWindowProcA(hwnd, message, wparam, lparam) }
}

/// See [`DefWindowProcA`].
pub extern "system" fn DefWindowProcW(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == wm::WM_PAINT {
        PAINT_PASSED_ON.set(true);
    }
    // SAFETY: the title's call, passed on as it is.
    unsafe { wm::DefWindowProcW(hwnd, message, wparam, lparam) }
}

/// A `WM_PAINT` for the title's procedure `title`. A console window
/// procedure answers it without painting and without passing it on, so
/// the update region stays pending, the system posts the same `WM_PAINT`
/// again every time the queue is empty, and a title thread that drains its
/// messages until none are left never stops (#2155). If the title neither
/// painted nor passed the message on, the region that was pending when it
/// got the message is the paint it declined. That region is validated before
/// the title's procedure runs, as `BeginPaint` does at a paint's start, so
/// whatever is invalidated while it runs (by it, another thread or the
/// system) goes into a fresh update region and stays pending, even where it
/// overlaps the one validated. A paint passed on to the default procedure
/// finds that region validated already; its `BeginPaint` has nothing left to
/// do, and the end state is the one it would have left.
///
/// # Safety
/// `hwnd` is a window of this thread and `title` its procedure.
unsafe fn paint(hwnd: HWND, title: wm::WNDPROC, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    use windows_sys::Win32::Graphics::Gdi::{
        CreateRectRgn, DeleteObject, GetUpdateRgn, NULLREGION,
    };
    // SAFETY: as the caller says.
    unsafe {
        let declined = CreateRectRgn(0, 0, 0, 0);
        let pending = !declined.is_null() && GetUpdateRgn(hwnd, declined, 0) > NULLREGION;
        if pending {
            start_paint(hwnd, declined);
        }
        let outer = PAINT_PASSED_ON.replace(false);
        let result = wm::CallWindowProcW(title, hwnd, wm::WM_PAINT, wparam, lparam);
        let passed_on = PAINT_PASSED_ON.replace(outer);
        if pending && !passed_on {
            said_declined();
        }
        if !declined.is_null() {
            DeleteObject(declined);
        }
        result
    }
}

/// Validates `region`, `hwnd`'s update region as a `WM_PAINT` for it is
/// handed to the title ([`paint`]).
fn start_paint(hwnd: HWND, region: windows_sys::Win32::Graphics::Gdi::HRGN) {
    use windows_sys::Win32::Graphics::Gdi::ValidateRgn;
    // SAFETY: a window of this thread and a region of ours.
    unsafe { ValidateRgn(hwnd, region) };
}

/// Says, once a run, that the title declined a paint ([`paint`]).
fn said_declined() {
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Ordering::Relaxed) {
        tracing::info!(
            "window: the title left a paint pending; validated it as the system's default procedure would"
        );
    }
}

/// Whether `message` is a direct close or a masked system close command.
fn is_close_request(message: u32, wparam: WPARAM) -> bool {
    message == wm::WM_CLOSE
        || (message == wm::WM_SYSCOMMAND && wparam & 0xFFF0 == wm::SC_CLOSE as usize)
}

/// How a close asked of the window is logged, if `message` is one and `close_target`
/// says it was sent to the title's window: a user close (`WM_SYSCOMMAND`/`SC_CLOSE`)
/// or a `WM_CLOSE` sent by another program (`Process.CloseMainWindow`, `taskkill`
/// without `/F`). Helper/child windows are ignored.
fn close_request(message: u32, wparam: WPARAM, close_target: bool) -> Option<&'static str> {
    match message {
        wm::WM_SYSCOMMAND if close_target && wparam & 0xFFF0 == wm::SC_CLOSE as usize => Some("window closed"),
        wm::WM_CLOSE if close_target => Some("window closed (WM_CLOSE)"),
        _ => None,
    }
}

/// Suspends the title as the console does when it ends it, runs `then`
/// (once), then ends the process. Returns at once; later calls do nothing.
pub(crate) fn end_title(why: &'static str, then: Box<dyn FnOnce() + Send>) {
    static ENDING: AtomicBool = AtomicBool::new(false);
    if ENDING.swap(true, Ordering::SeqCst) {
        return;
    }
    let suspend = routines().clone();
    tracing::info!(routines = suspend.len(), "title: suspending ({why})");
    // Whoever comes first (the routines or the deadline) runs `then`; the
    // other waits for it, so the process never ends halfway through.
    let then = std::sync::Arc::new(Mutex::new(Some(then)));
    let finish = move |how: &str| {
        let mut then = then.lock().unwrap_or_else(|e| e.into_inner());
        tracing::info!("title: ending ({how})");
        if let Some(then) = then.take() {
            then();
        }
        end();
    };
    let late = finish.clone();
    // Not on the calling thread: titles hand the suspend to their window
    // thread and wait for it inside the routine.
    std::thread::spawn(move || {
        larp_tracy::thread_name("larp: title suspend routines");
        super::placement::title_thread();
        for (_, routine, context) in suspend {
            routine(1, context as *mut c_void);
        }
        finish("suspended");
    });
    std::thread::spawn(move || {
        std::thread::sleep(SUSPEND_DEADLINE);
        late("did not finish suspending in time");
    });
}

/// Set in the environment of a relaunched `larp`: an inherited handle
/// of the process it replaces.
const RELAUNCHED_FROM: &str = "LARP_RELAUNCHED_FROM";

/// Starts `larp` again with `args` (after the title has suspended); the
/// new process waits until this one has ended.
pub(crate) fn relaunch(args: Vec<std::ffi::OsString>) {
    use windows_sys::Win32::Foundation::{DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE};
    let mut me: HANDLE = std::ptr::null_mut();
    // SAFETY: an inheritable duplicate of our own process handle.
    let duplicated = unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            GetCurrentProcess(),
            GetCurrentProcess(),
            &mut me,
            0,
            1,
            DUPLICATE_SAME_ACCESS,
        )
    } != 0;
    let spawned = std::env::current_exe().and_then(|exe| {
        let mut command = std::process::Command::new(exe);
        command.args(&args);
        if duplicated {
            command.env(RELAUNCHED_FROM, (me as usize).to_string());
        }
        command.spawn()
    });
    match spawned {
        Ok(child) => tracing::info!(pid = child.id(), ?args, "relaunch: started"),
        Err(e) => tracing::warn!(%e, "relaunch: failed, the title just ends"),
    }
}

/// In a relaunched `larp`: waits (30 s at most) for the process it
/// replaces to be gone, so the two never share the title's files.
pub fn wait_for_previous() {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::Threading::WaitForSingleObject;
    let Some(handle) = std::env::var(RELAUNCHED_FROM)
        .ok()
        .and_then(|h| h.parse::<usize>().ok())
    else {
        return;
    };
    // SAFETY: removing our own variable before any other thread reads it.
    unsafe { std::env::remove_var(RELAUNCHED_FROM) };
    let handle = handle as HANDLE;
    // SAFETY: the inherited process handle the previous process gave us.
    unsafe {
        WaitForSingleObject(handle, 30_000);
        CloseHandle(handle);
    }
}

fn end() {
    // Compiled host pipelines kept for the next run.
    larp_gpu::pipeline::save_pipeline_cache();
    // SAFETY: ends this process, as the console ends a suspended title.
    unsafe { TerminateProcess(GetCurrentProcess(), 0) };
}

pub(crate) fn module() -> HleModule {
    HleModule {
        name: "lifecycle",
        dlls: &[
            "api-ms-win-core-psm-appnotify-*",
            "ext-ms-win-rtcore-ntuser-window-*",
        ],
        exports: vec![
            hle_export!(RegisterAppStateChangeNotification),
            hle_export!(UnregisterAppStateChangeNotification),
            hle_export!(CreateWindowExW),
            hle_export!(CreateWindowExA),
            hle_export!(DefWindowProcA),
            hle_export!(DefWindowProcW),
        ],
    }
}

#[cfg(test)]
mod size_tests {
    use super::{RECT, fit_into, scaled_for};

    #[test]
    fn a_size_at_200_percent_is_doubled_and_at_100_unchanged() {
        assert_eq!(scaled_for(192, 1280, 720), (2560, 1440));
        assert_eq!(scaled_for(96, 1280, 720), (1280, 720));
    }

    #[test]
    fn a_size_at_150_percent_is_rounded() {
        assert_eq!(scaled_for(144, 1280, 721), (1920, 1082));
    }

    #[test]
    fn cw_usedefault_is_not_scaled() {
        let default = i32::MIN; // CW_USEDEFAULT
        assert_eq!(scaled_for(192, default, default), (default, default));
    }

    #[test]
    fn a_scaled_size_bigger_than_the_screen_is_then_fitted() {
        // 3840x2160 at 200% on a 5120x1400 work area (physical pixels).
        let area = RECT {
            left: 0,
            top: 0,
            right: 5120,
            bottom: 1400,
        };
        let (w, h) = scaled_for(192, 3840, 2160);
        assert_eq!(fit_into(&area, w, h), (2488, 1400));
    }
}

#[cfg(test)]
mod erase_tests {
    use super::*;
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetPixel,
        GetStockObject, PatBlt, ReleaseDC, SelectObject, WHITE_BRUSH, WHITENESS,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

    extern "system" fn default_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        // SAFETY: the system's default procedure for the test window.
        unsafe { wm::DefWindowProcW(hwnd, message, wparam, lparam) }
    }

    /// A title window whose class erases with a white brush (as
    /// `COLOR_WINDOW + 1` is in the light theme), made through the layer's
    /// `CreateWindowExW` so `hook` puts our procedure in front of the
    /// title's, is erased black; the title's procedure alone would paint
    /// the class's brush.
    #[test]
    fn a_title_window_with_a_white_class_brush_is_erased_black() {
        // SAFETY: a class and a hidden window of this test's thread, a
        // memory device context, all released before the test ends.
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let class_name = w!("larp-test-white-brush");
            let class = wm::WNDCLASSEXW {
                cbSize: size_of::<wm::WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(default_proc),
                hInstance: instance,
                hbrBackground: GetStockObject(WHITE_BRUSH),
                lpszClassName: class_name,
                ..std::mem::zeroed()
            };
            assert_ne!(wm::RegisterClassExW(&class), 0);
            let hwnd = super::CreateWindowExW(
                0,
                class_name,
                w!("larp test"),
                wm::WS_OVERLAPPEDWINDOW,
                0,
                0,
                96,
                72,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            );
            assert!(!hwnd.is_null());
            assert_eq!(
                wm::GetWindowLongPtrW(hwnd, wm::GWLP_WNDPROC),
                window_proc as *const () as isize,
                "the layer's CreateWindowExW hooked the window"
            );
            let title = wm::GetPropW(hwnd, TITLE_PROC);
            assert_eq!(
                title as usize, default_proc as *const () as usize,
                "the title's own procedure is kept for forwarding"
            );
            let screen = GetDC(hwnd);
            let dc = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, 96, 72);
            let old = SelectObject(dc, bitmap);

            assert_ne!(PatBlt(dc, 0, 0, 96, 72, WHITENESS), 0);
            let title = std::mem::transmute::<*mut c_void, wm::WNDPROC>(title);
            assert_ne!(
                wm::CallWindowProcW(title, hwnd, wm::WM_ERASEBKGND, dc as usize, 0),
                0
            );
            assert_ne!(
                GetPixel(dc, 4, 4),
                0,
                "the title's own procedure paints its class's (white) brush"
            );

            assert_ne!(PatBlt(dc, 0, 0, 96, 72, WHITENESS), 0);
            assert_eq!(wm::SendMessageW(hwnd, wm::WM_ERASEBKGND, dc as usize, 0), 1);
            assert_eq!(
                GetPixel(dc, 4, 4),
                0,
                "erased black through the layer's procedure"
            );

            SelectObject(dc, old);
            DeleteObject(bitmap);
            DeleteDC(dc);
            ReleaseDC(hwnd, screen);
            wm::DestroyWindow(hwnd);
            wm::UnregisterClassW(class_name, instance);
        }
    }
}

#[cfg(test)]
mod close_tests {
    use super::*;

    #[test]
    fn direct_and_system_close_requests_are_recognized_and_target_filtered() {
        assert!(is_close_request(wm::WM_CLOSE, 0));
        assert!(is_close_request(wm::WM_SYSCOMMAND, wm::SC_CLOSE as usize | 1));
        assert!(!is_close_request(wm::WM_SYSCOMMAND, wm::SC_MINIMIZE as usize));
        assert!(!is_close_request(wm::WM_SYSCOMMAND, wm::SC_KEYMENU as usize));
        assert!(!is_close_request(wm::WM_NCDESTROY, wm::SC_CLOSE as usize));
        assert_eq!(
            close_request(wm::WM_SYSCOMMAND, wm::SC_CLOSE as usize, true),
            Some("window closed")
        );
        assert_eq!(
            close_request(wm::WM_CLOSE, 0, true),
            Some("window closed (WM_CLOSE)")
        );
        assert_eq!(close_request(wm::WM_SYSCOMMAND, wm::SC_CLOSE as usize, false), None);
        assert_eq!(close_request(wm::WM_CLOSE, 0, false), None);
        assert_eq!(close_request(wm::WM_SYSCOMMAND, wm::SC_MINIMIZE as usize, true), None);
    }
}

#[cfg(test)]
mod paint_tests {
    use super::*;
    use windows_sys::Win32::Graphics::Gdi::{GetUpdateRect, InvalidateRect, ValidateRect};

    /// What the test procedure does with a WM_PAINT.
    #[derive(Clone, Copy)]
    enum Title {
        /// Answers it without painting (a console procedure).
        Ignores,
        /// Passes it on to the default procedure (ours, as the title's
        /// import is bound), then asks for another paint of the same area.
        PassesOnThenInvalidates,
        /// Answers it without painting, but something invalidates another
        /// area of the window meanwhile.
        IgnoresWhileInvalidated,
        /// Answers it without painting while another thread invalidates
        /// part of the very area the paint was for.
        IgnoresWhileOverlapInvalidated,
    }

    thread_local! {
        static TITLE: std::cell::Cell<Title> = const { std::cell::Cell::new(Title::Ignores) };
        /// The WM_PAINTs the test procedure was handed.
        static PAINTS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }

    const ELSEWHERE: RECT = RECT {
        left: 40,
        top: 40,
        right: 50,
        bottom: 50,
    };

    /// Inside the area the overlap test's paint is for.
    const INSIDE: RECT = RECT {
        left: 2,
        top: 2,
        right: 6,
        bottom: 6,
    };

    extern "system" fn title_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if message == wm::WM_PAINT {
            PAINTS.set(PAINTS.get() + 1);
            // SAFETY: our test window, on this thread.
            unsafe {
                match TITLE.get() {
                    Title::Ignores => {}
                    Title::PassesOnThenInvalidates => {
                        DefWindowProcW(hwnd, message, wparam, lparam);
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                    }
                    Title::IgnoresWhileInvalidated => {
                        InvalidateRect(hwnd, &ELSEWHERE, 0);
                    }
                    Title::IgnoresWhileOverlapInvalidated => {
                        let window = hwnd as usize;
                        std::thread::spawn(move || {
                            // SAFETY: the window outlives this join.
                            InvalidateRect(window as HWND, &INSIDE, 0);
                        })
                        .join()
                        .unwrap();
                    }
                }
            }
            return 0;
        }
        // SAFETY: the system's default for everything else.
        unsafe { wm::DefWindowProcW(hwnd, message, wparam, lparam) }
    }

    /// A window of class `title_proc` behind our procedure, put there by
    /// `hook`, doing `what` with a WM_PAINT.
    fn window(what: Title) -> HWND {
        TITLE.set(what);
        // SAFETY: a window of this test's thread, destroyed by the caller.
        unsafe {
            let class = w!("larp-paint-test");
            let wc = wm::WNDCLASSW {
                lpfnWndProc: Some(title_proc),
                lpszClassName: class,
                ..std::mem::zeroed()
            };
            wm::RegisterClassW(&wc);
            let hwnd = wm::CreateWindowExW(
                // Shown (a hidden window has no update region) but off every
                // monitor, never activated and kept off the taskbar.
                wm::WS_EX_TOOLWINDOW | wm::WS_EX_NOACTIVATE,
                class,
                w!(""),
                wm::WS_POPUP | wm::WS_VISIBLE,
                -32000,
                -32000,
                64,
                64,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            assert!(!hwnd.is_null());
            hook(hwnd);
            assert_eq!(
                wm::GetWindowLongPtrW(hwnd, wm::GWLP_WNDPROC),
                window_proc as *const () as isize
            );
            hwnd
        }
    }

    /// The bounds of `hwnd`'s update region, `None` with nothing pending.
    fn pending(hwnd: HWND) -> Option<(i32, i32, i32, i32)> {
        let mut r = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: our window, on this thread.
        (unsafe { GetUpdateRect(hwnd, &mut r, 0) } != 0)
            .then_some((r.left, r.top, r.right, r.bottom))
    }

    #[test]
    fn a_paint_the_title_declines_is_validated() {
        let hwnd = window(Title::Ignores);
        // SAFETY: our window, on this thread.
        unsafe {
            InvalidateRect(hwnd, std::ptr::null(), 0);
            assert!(pending(hwnd).is_some());
            wm::SendMessageW(hwnd, wm::WM_PAINT, 0, 0);
            assert_eq!(pending(hwnd), None);
            wm::DestroyWindow(hwnd);
        }
    }

    #[test]
    fn a_paint_passed_on_then_asked_for_again_stays_pending() {
        let hwnd = window(Title::PassesOnThenInvalidates);
        // SAFETY: our window, on this thread.
        unsafe {
            InvalidateRect(hwnd, std::ptr::null(), 0);
            wm::SendMessageW(hwnd, wm::WM_PAINT, 0, 0);
            // The title painted (through the default procedure) and asked
            // for the next paint: that request is not ours to clear.
            assert_eq!(pending(hwnd), Some((0, 0, 64, 64)));
            wm::DestroyWindow(hwnd);
        }
    }

    #[test]
    fn only_the_declined_area_is_validated() {
        let hwnd = window(Title::IgnoresWhileInvalidated);
        // SAFETY: our window, on this thread.
        unsafe {
            let declined = RECT {
                left: 0,
                top: 0,
                right: 10,
                bottom: 10,
            };
            InvalidateRect(hwnd, &declined, 0);
            wm::SendMessageW(hwnd, wm::WM_PAINT, 0, 0);
            // The area invalidated while the title ran is still pending.
            assert_eq!(pending(hwnd), Some((40, 40, 50, 50)));
            wm::DestroyWindow(hwnd);
        }
    }

    #[test]
    fn a_request_overlapping_the_declined_area_while_the_title_runs_stays_pending() {
        let hwnd = window(Title::IgnoresWhileOverlapInvalidated);
        // SAFETY: our window, on this thread.
        unsafe {
            let declined = RECT {
                left: 0,
                top: 0,
                right: 10,
                bottom: 10,
            };
            InvalidateRect(hwnd, &declined, 0);
            wm::SendMessageW(hwnd, wm::WM_PAINT, 0, 0);
            // Another thread asked for part of the same area while the title
            // ran: that request is still pending, the rest was validated.
            assert_eq!(pending(hwnd), Some((2, 2, 6, 6)));
            wm::DestroyWindow(hwnd);
        }
    }

    /// Delivers what this thread's queue holds for `hwnd`, as a message
    /// loop does (the system makes a WM_PAINT when nothing else is queued
    /// and the window has an update region); stops after `most` messages, so
    /// a paint that never ends shows as `most` paints instead of a hang.
    /// The WM_PAINTs the title was handed.
    fn pump(hwnd: HWND, most: u32) -> u32 {
        PAINTS.set(0);
        // SAFETY: our window's messages, on this thread.
        unsafe {
            let mut message: wm::MSG = std::mem::zeroed();
            for _ in 0..most {
                if wm::PeekMessageW(&mut message, hwnd, 0, 0, wm::PM_REMOVE) == 0 {
                    break;
                }
                wm::DispatchMessageW(&message);
            }
        }
        PAINTS.get()
    }

    #[test]
    fn the_system_s_paints_after_a_resize_a_restore_and_a_request_reach_a_declining_title_once_each() {
        let hwnd = window(Title::Ignores);
        // SAFETY: our window, on this thread.
        unsafe {
            // On a monitor, which a window off every monitor never is
            // invalidated for, but unseen: layered at alpha 0, and clicks
            // pass through it.
            let ex = wm::GetWindowLongPtrW(hwnd, wm::GWL_EXSTYLE);
            wm::SetWindowLongPtrW(hwnd, wm::GWL_EXSTYLE, ex | (wm::WS_EX_LAYERED | wm::WS_EX_TRANSPARENT) as isize);
            wm::SetLayeredWindowAttributes(hwnd, 0, 0, wm::LWA_ALPHA);
            wm::SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 64, 64, wm::SWP_NOZORDER | wm::SWP_NOACTIVATE);
            pump(hwnd, 100);
            // Larger: the system invalidates the new area.
            wm::SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 128, 128, wm::SWP_NOMOVE | wm::SWP_NOZORDER | wm::SWP_NOACTIVATE);
            assert_eq!(pump(hwnd, 100), 1, "after the resize");
            assert_eq!(pending(hwnd), None);
            // Hidden then shown again, as a restore does: the whole window.
            wm::ShowWindow(hwnd, wm::SW_HIDE);
            wm::ShowWindow(hwnd, wm::SW_SHOWNA);
            assert_eq!(pump(hwnd, 100), 1, "after the restore");
            assert_eq!(pending(hwnd), None);
            // A later request is delivered again, not lost.
            InvalidateRect(hwnd, &INSIDE, 0);
            assert_eq!(pump(hwnd, 100), 1, "after a new request");
            assert_eq!(pending(hwnd), None);
            wm::DestroyWindow(hwnd);
        }
    }

    #[test]
    fn nothing_pending_is_left_alone() {
        let hwnd = window(Title::Ignores);
        // SAFETY: our window, on this thread.
        unsafe {
            // Validated already: the extra WM_PAINT finds nothing to do.
            ValidateRect(hwnd, std::ptr::null());
            wm::SendMessageW(hwnd, wm::WM_PAINT, 0, 0);
            assert_eq!(pending(hwnd), None);
            // Other messages never validate a pending region.
            InvalidateRect(hwnd, std::ptr::null(), 0);
            wm::SendMessageW(hwnd, wm::WM_NULL, 0, 0);
            assert!(pending(hwnd).is_some());
            wm::DestroyWindow(hwnd);
        }
    }
}
