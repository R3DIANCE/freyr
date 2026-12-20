#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// The demo fixture replaces the live model, leaving sync code unused.
#![cfg_attr(feature = "demo", allow(dead_code))]

//! Freyr: a native, multi-account Gmail client built with GPUI.

mod components;
mod desktop;
mod icons;
mod mail;
mod providers;
mod theme;
mod util;
mod workspace;

use std::borrow::Cow;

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
            |window, cx| cx.new(|cx| workspace::Workspace::new(window, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
