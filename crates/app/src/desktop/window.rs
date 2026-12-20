//! Hiding the window to the tray and bringing it back.

use gpui::{App, Window};

/// Hides the window (Windows: removed from the taskbar; macOS: app hidden).
pub fn hide(window: &mut Window, cx: &mut App) {
    #[cfg(windows)]
    if let Some(hwnd) = win::hwnd(window) {
        win::show_cmd(hwnd, false);
        return;
    }
    #[cfg(target_os = "macos")]
    {
        let _ = window;
        cx.hide();
        return;
    }
    #[allow(unreachable_code)]
    {
        let _ = cx;
        window.minimize_window();
    }
}

/// Restores, raises and focuses the window.
pub fn show(window: &mut Window, cx: &mut App) {
    #[cfg(windows)]
    if let Some(hwnd) = win::hwnd(window) {
        win::show_cmd(hwnd, true);
    }
    #[cfg(target_os = "macos")]
    cx.activate(true);
    let _ = cx;
    window.activate_window();
}

/// Whether the window is on screen (not hidden to the tray or minimized).
pub fn is_visible(window: &Window) -> bool {
    #[cfg(windows)]
    if let Some(hwnd) = win::hwnd(window) {
        return win::visible(hwnd);
    }
    let _ = window;
    true
}

#[cfg(windows)]
mod win {
    use gpui::Window;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{
            IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow, SW_HIDE, SW_RESTORE, SW_SHOW,
        },
    };

    pub fn hwnd(window: &Window) -> Option<HWND> {
        match HasWindowHandle::window_handle(window).ok()?.as_raw() {
            RawWindowHandle::Win32(h) => Some(h.hwnd.get() as HWND),
            _ => None,
        }
    }

    pub fn show_cmd(hwnd: HWND, show: bool) {
        // SAFETY: `hwnd` comes from GPUI's live window.
        unsafe {
            if !show {
                ShowWindow(hwnd, SW_HIDE);
            } else if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
                SetForegroundWindow(hwnd);
            } else {
                ShowWindow(hwnd, SW_SHOW);
                SetForegroundWindow(hwnd);
            }
        }
    }

    pub fn visible(hwnd: HWND) -> bool {
        // SAFETY: as above.
        unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 }
    }
}
