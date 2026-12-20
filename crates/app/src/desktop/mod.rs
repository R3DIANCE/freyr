//! Desktop integration: the system tray, hiding and showing the window, new-mail
//! notifications and sounds, and starting with the OS session.
//!
//! Everything here is best-effort: a missing tray (most Linux desktops without an
//! appindicator host) or a refused notification never stops the app.

pub mod autostart;
pub mod icon;
pub mod notify;
pub mod sound;
pub mod tray;
pub mod window;

#[cfg(windows)]
mod registry;

/// Passed by the login item so Freyr starts hidden in the tray.
pub const BACKGROUND_ARG: &str = "--background";

pub fn started_in_background() -> bool {
    std::env::args().any(|a| a == BACKGROUND_ARG)
}
