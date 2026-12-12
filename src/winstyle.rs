//! Windows-only window plumbing:
//! - Windows 11 frame for the borderless window (rounded corners, navy 1 px border);
//! - one copy at a time: launching again brings the open copy forward instead;
//! - showing the window from other threads (tray, hotkey), which works even while it is hidden.
//! Elsewhere these are no-ops.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::OnceLock;

static HWND_RAW: AtomicIsize = AtomicIsize::new(0);
/// Set when another launch asked us to come forward; read by the UI.
pub static SHOW: AtomicBool = AtomicBool::new(false);
static CTX: OnceLock<eframe::egui::Context> = OnceLock::new();

pub fn set_ctx(ctx: &eframe::egui::Context) { let _ = CTX.set(ctx.clone()); }

#[cfg(windows)]
pub fn apply(frame: &eframe::Frame) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
    let Ok(h) = frame.window_handle() else { return };
    let RawWindowHandle::Win32(w) = h.as_raw() else { return };
    HWND_RAW.store(w.hwnd.get(), Ordering::SeqCst);
    let hwnd = HWND(w.hwnd.get() as *mut _);
    let corner = DWMWCP_ROUND;
    let border: u32 = 0x0040_2e26; // #262e40 as COLORREF (0x00BBGGRR)
    unsafe {
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &corner as *const _ as *const _, std::mem::size_of_val(&corner) as u32);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &border as *const _ as *const _, 4);
    }
}
#[cfg(not(windows))]
pub fn apply(_frame: &eframe::Frame) {}

/// Shows, restores and focuses the window straight through Windows. A hidden window gets no
/// repaints, so asking egui alone to show it may never run.
#[cfg(windows)]
pub fn force_show() {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW};
    let raw = HWND_RAW.load(Ordering::SeqCst);
    if raw != 0 {
        let h = HWND(raw as *mut _);
        unsafe {
            let _ = ShowWindow(h, if IsIconic(h).as_bool() { SW_RESTORE } else { SW_SHOW });
            let _ = SetForegroundWindow(h);
        }
    }
    if let Some(c) = CTX.get() { c.request_repaint(); }
}
#[cfg(not(windows))]
pub fn force_show() { if let Some(c) = CTX.get() { c.request_repaint(); } }

/// True for the first copy. A second copy wakes the first one (it comes forward) and returns false.
#[cfg(windows)]
pub fn first_instance() -> bool {
    use windows::core::w;
    use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject, INFINITE};
    use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};
    // Started by an update: the old copy is closing, so wait for it (up to 10 s) instead of waking it.
    let updated = std::env::args().any(|a| a == "--updated");
    let mut tries = 0;
    let ev = loop {
        let Ok(ev) = (unsafe { CreateEventW(None, false, false, w!("Local\\NXTVault.SingleInstance")) }) else { return true };
        if unsafe { GetLastError() } != ERROR_ALREADY_EXISTS { break ev; }
        if updated && tries < 50 { unsafe { let _ = CloseHandle(ev); } tries += 1; std::thread::sleep(std::time::Duration::from_millis(200)); continue; }
        unsafe { let _ = AllowSetForegroundWindow(ASFW_ANY); let _ = SetEvent(ev); }
        return false;
    };
    let raw = ev.0 as isize; // the handle stays open for the life of the process
    std::thread::spawn(move || loop {
        let ev = windows::Win32::Foundation::HANDLE(raw as *mut _);
        unsafe { WaitForSingleObject(ev, INFINITE); }
        SHOW.store(true, Ordering::SeqCst);
        force_show();
    });
    true
}
#[cfg(not(windows))]
pub fn first_instance() -> bool { true }
