#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// The demo fixture replaces the live model, leaving sync code unused.
#![cfg_attr(feature = "demo", allow(dead_code))]

//! Freyr: a native, multi-account Gmail client built with GPUI.

mod components;
mod desktop;
mod extensions;
mod icons;
mod instance;
mod mail;
mod providers;
mod stats;
mod theme;
mod update;
mod updater;
mod util;
mod workspace;
#[cfg(test)]
mod hotkeys;

use std::{borrow::Cow, time::Duration};

use gpui::{prelude::*, px, size, App, Bounds, TitlebarOptions, WindowBounds, WindowOptions};
use gpui_platform::application;

fn load_fonts(cx: &App) {
    let fonts = vec![
        Cow::Borrowed(icons::PLEX_REGULAR),
        Cow::Borrowed(include_bytes!("../assets/fonts/ibm-plex-sans/IBMPlexSans-SemiBold.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/ibm-plex-sans/IBMPlexSans-Italic.ttf").as_slice()),
    ];
    if let Err(err) = cx.text_system().add_fonts(fonts) {
        log::warn!("failed to load IBM Plex Sans: {err:#}");
    }
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,freyr=info")).init();

    // One Freyr per user: a second launch brings the running one forward.
    // A freshly updated binary first waits for its predecessor to exit.
    // The sample-data build runs beside a real copy (screenshots) without
    // handing off to it.
    let dir = if cfg!(feature = "demo") {
        std::env::temp_dir().join("Freyr-demo")
    } else {
        dirs::config_dir().unwrap_or_else(std::env::temp_dir).join("Freyr")
    };
    let wait = if update::was_updated() { Duration::from_secs(10) } else { Duration::ZERO };
    let show_requests = match instance::acquire(&dir, wait) {
        Ok(instance::Role::Primary(mut instance)) => {
            let rx = instance.show_requests.take();
            // Held (with its lock) for the life of the process.
            Box::leak(Box::new(instance));
            rx
        }
        Ok(instance::Role::Secondary) => return,
        Err(e) => {
            log::warn!("single-instance check failed, continuing: {e}");
            None
        }
    };

    application().with_assets(icons::Assets).run(|cx: &mut App| {
        load_fonts(cx);
        workspace::bind_keys(cx);
        cx.on_action(|_: &workspace::Quit, cx| cx.quit());

        let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Freyr".into()),
                    appears_transparent: true,
                    ..Default::default()
                }),
                window_min_size: Some(size(px(900.), px(560.))),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| workspace::Workspace::new(show_requests, window, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
