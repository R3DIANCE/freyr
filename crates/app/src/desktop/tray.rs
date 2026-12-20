//! System tray icon: unread badge and count in the tooltip, click to show or
//! hide the window, and a menu for common actions.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrayCommand {
    Toggle,
    Open,
    Compose,
    Refresh,
    Settings,
    Quit,
}

#[cfg(any(windows, target_os = "macos"))]
mod imp {
    use super::TrayCommand;
    use crate::desktop::icon;
    use tray_icon::{
        menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    };

    pub struct Tray {
        icon: TrayIcon,
        unread: Option<u64>,
    }

    fn image(unread: bool) -> Option<Icon> {
        Icon::from_rgba(icon::rgba(unread), icon::SIZE, icon::SIZE).ok()
    }

    impl Tray {
        /// Must be called on the main thread once the app is running.
        pub fn new() -> Option<Self> {
            let menu = Menu::new();
            let items = [
                MenuItem::with_id("open", "Open Freyr", true, None),
                MenuItem::with_id("compose", "Compose", true, None),
                MenuItem::with_id("refresh", "Check for new mail", true, None),
                MenuItem::with_id("settings", "Settings…", true, None),
            ];
            for item in &items {
                menu.append(item).ok()?;
            }
            menu.append(&PredefinedMenuItem::separator()).ok()?;
            menu.append(&MenuItem::with_id("quit", "Quit Freyr", true, None)).ok()?;
            let icon = TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .with_tooltip("Freyr")
                .with_icon(image(false)?)
                .build()
                .map_err(|e| log::warn!("tray: {e}"))
                .ok()?;
            Some(Self { icon, unread: None })
        }

        /// Shows the unread total as a badge and in the tooltip.
        pub fn set_unread(&mut self, unread: u64) {
            if self.unread == Some(unread) {
                return;
            }
            let had = self.unread.is_some_and(|u| u > 0);
            self.unread = Some(unread);
            if had != (unread > 0) {
                let _ = self.icon.set_icon(image(unread > 0));
            }
            let tip = match unread {
                0 => "Freyr: no unread mail".to_string(),
                1 => "Freyr: 1 unread message".to_string(),
                n => format!("Freyr: {n} unread messages"),
            };
            let _ = self.icon.set_tooltip(Some(tip));
        }

        /// Drains pending clicks and menu choices.
        pub fn poll() -> Vec<TrayCommand> {
            let mut out = Vec::new();
            while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
                if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                    out.push(TrayCommand::Toggle);
                }
            }
            while let Ok(ev) = MenuEvent::receiver().try_recv() {
                out.push(match ev.id.as_ref() {
                    "open" => TrayCommand::Open,
                    "compose" => TrayCommand::Compose,
                    "refresh" => TrayCommand::Refresh,
                    "settings" => TrayCommand::Settings,
                    "quit" => TrayCommand::Quit,
                    _ => continue,
                });
            }
            out
        }
    }
}

/// No tray on this platform (Linux appindicator support would need GTK).
#[cfg(not(any(windows, target_os = "macos")))]
mod imp {
    use super::TrayCommand;

    pub struct Tray;

    impl Tray {
        pub fn new() -> Option<Self> {
            None
        }
        pub fn set_unread(&mut self, _: u64) {}
        pub fn poll() -> Vec<TrayCommand> {
            Vec::new()
        }
    }
}

pub use imp::Tray;
