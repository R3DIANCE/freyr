//! Settings panel: appearance, window and tray behaviour, notifications and
//! sounds, plus an About section with the build version.

use gpui::{
    div, prelude::*, px, rgb, rgba, AnyElement, ClickEvent, Context, FontWeight, MouseButton, SharedString,
};
use mail_store::{NotificationSound, Settings, ThemePreference};

use crate::{
    components::ui::{button, ghost_icon, icon_button, toggle, VERSION},
    desktop,
    icons::{self, icon},
    mail::Mail,
    theme,
    updater::UpdateState,
    workspace::Workspace,
};


fn section(title: &'static str) -> gpui::Div {
    div()
        .pt_3()
        .pb_1()
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(theme::dim()))
        .child(title.to_uppercase())
}

/// A labelled row with a control on the right.
fn row(title: &'static str, detail: impl Into<SharedString>, control: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap_4()
        .py_2()
        .border_b_1()
        .border_color(rgb(theme::border()))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_color(rgb(theme::text())).child(title))
                .child(div().text_size(px(12.)).text_color(rgb(theme::muted())).child(detail.into())),
        )
        .child(control)
}

/// A switch bound to one boolean setting.
fn switch(
    id: &'static str,
    on: bool,
    enabled: bool,
    set: fn(&mut Settings, bool),
    cx: &Context<Workspace>,
) -> impl IntoElement {
    toggle(id, on).when(!enabled, |d| d.opacity(0.4)).when(enabled, |d| {
        d.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_setting(|s| set(s, !on), cx)))
    })
}

fn segmented<T: Copy + PartialEq + 'static>(
    id: &'static str,
    value: T,
    options: &[(&'static str, T)],
    on_pick: fn(&mut Workspace, T, &mut Context<Workspace>),
    cx: &Context<Workspace>,
) -> impl IntoElement {
    div()
        .flex()
        .rounded_sm()
        .overflow_hidden()
        .border_1()
        .border_color(rgb(theme::border_strong()))
        .children(options.iter().enumerate().map(|(ix, &(label, v))| {
            let on = v == value;
            div()
                .id((id, ix))
                .px_3()
                .h(px(26.))
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(px(12.))
                .when(on, |d| d.bg(rgb(theme::selected())).text_color(rgb(theme::text())))
                .when(!on, |d| d.text_color(rgb(theme::muted())).hover(|d| d.bg(rgb(theme::hover()))))
                .child(label)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| on_pick(this, v, cx)))
        }))
}

pub fn render(ws: &Workspace, mail: &Mail, cx: &Context<Workspace>) -> AnyElement {
    let (update_status, update_action) = {
        let u = ws.updater.read(cx);
        let check = || {
            button("upd-check", "Check now", false)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.updater.update(cx, |u, cx| u.check(cx))))
                .into_any_element()
        };
        match &u.state {
            UpdateState::Idle => ("Not checked yet.".to_string(), check()),
            UpdateState::Checking => ("Checking…".into(), div().into_any_element()),
            UpdateState::UpToDate => (format!("Freyr {VERSION} is the latest version."), check()),
            UpdateState::Available(r) => (
                format!("Freyr {} is available.", r.version),
                icon_button("upd-install", icons::DOWNLOAD, "Install", true)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.updater.update(cx, |u, cx| u.install(cx))))
                    .into_any_element(),
            ),
            UpdateState::Downloading { version, progress } => (
                format!("Downloading {version}… {}%", (progress * 100.0).round() as u32),
                div().into_any_element(),
            ),
            UpdateState::Ready(v) => (
                format!("Freyr {v} is installed. It takes over the next time Freyr is hidden, or now:"),
                button("upd-restart", "Restart now", true)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.restart_for_update(cx)))
                    .into_any_element(),
            ),
            UpdateState::Failed(e) => (e.clone(), check()),
        }
    };
    let s = mail.settings();
    let has_tray = ws.has_tray();
    let dark = theme::is_dark();

    let panel = div()
        .id("settings-panel")
        .w(px(600.))
        .max_w_full()
        .max_h(px(640.))
        .overflow_y_scroll()
        .p_5()
        .rounded_lg()
        .bg(rgb(theme::elevated()))
        .border_1()
        .border_color(rgb(theme::border_strong()))
        .shadow_lg()
        .flex()
        .flex_col()
        // Clicks inside the panel must not reach the backdrop.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(icon(icons::SETTINGS, 18., theme::accent()))
                .child(div().flex_1().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).child("Settings"))
                .child(ghost_icon("settings-close", icons::CLOSE).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| this.close_settings(cx),
                ))),
        )
        // ---------------------------------------------------------- general
        .child(section("General"))
        .child(row(
            "Theme",
            "Delta's dark or light palette. Press T to switch.",
            segmented(
                "theme",
                if dark { ThemePreference::Dark } else { ThemePreference::Light },
                &[("Dark", ThemePreference::Dark), ("Light", ThemePreference::Light)],
                |this, v, cx| {
                    if (v == ThemePreference::Dark) != theme::is_dark() {
                        this.mail.update(cx, |m, cx| m.toggle_theme(cx));
                    }
                },
                cx,
            ),
        ))
        .child(row(
            "Close to tray",
            if has_tray {
                "Closing the window keeps Freyr running in the tray and checking for mail."
            } else {
                "Not available: this desktop has no system tray."
            },
            switch("close-to-tray", s.close_to_tray && has_tray, has_tray, |s, v| s.close_to_tray = v, cx),
        ))
        .child(row(
            "Open at login",
            "Start Freyr in the tray when you sign in to your computer.",
            switch(
                "open-at-login",
                s.open_at_login,
                desktop::autostart::supported(),
                |s, v| s.open_at_login = v,
                cx,
            ),
        ))
        // ---------------------------------------------------- notifications
        .child(section("Notifications"))
        .child(row(
            "Desktop notifications",
            "Announce new mail while Freyr isn't the active window.",
            switch("notifications", s.notifications, true, |s, v| s.notifications = v, cx),
        ))
        .child(row(
            "Show sender and subject",
            "Turn off to show only a message count on screen.",
            switch(
                "notification-preview",
                s.notification_preview,
                s.notifications,
                |s, v| s.notification_preview = v,
                cx,
            ),
        ))
        .child(row(
            "Sound",
            "Play a sound when new mail arrives.",
            switch("sound", s.sound, true, |s, v| s.sound = v, cx),
        ))
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .py_2()
                .when(!s.sound, |d| d.opacity(0.4))
                .child(icon(icons::VOLUME, 15., theme::muted()))
                .child(div().flex_1().text_size(px(12.)).text_color(rgb(theme::muted())).child("Sound"))
                .child(segmented(
                    "sound-choice",
                    s.sound_choice,
                    &[
                        ("New mail", NotificationSound::Mail),
                        ("Notify", NotificationSound::Notify),
                        ("Chime", NotificationSound::Chime),
                    ],
                    |this, v, cx| {
                        this.set_setting(|s| s.sound_choice = v, cx);
                        desktop::sound::play(v);
                    },
                    cx,
                ))
                .child(icon_button("sound-test", icons::BELL, "Test", false).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| this.test_notification(cx),
                ))),
        )
        // ---------------------------------------------------------- privacy
        .child(section("Privacy"))
        .child(row(
            "Count me in the public user count",
            "One anonymous request to GitHub per hour, with no identifiers or data. Freyr's only telemetry.",
            switch("set-usage-ping", s.usage_ping, true, |s, v| s.usage_ping = v, cx),
        ))
        // ------------------------------------------------------- extensions
        .child(section("Extensions"))
        .child(row(
            "Extensions",
            format!("{} installed. Free add-ons like Privacy Blur.", s.extensions.installed.len()),
            icon_button("open-extensions", icons::BLOCKS, "Browse", false)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_extensions(cx))),
        ))
        // ---------------------------------------------------------- updates
        .child(section("Updates"))
        .child(row(
            "Install updates automatically",
            "Signed updates download in the background and apply on the next restart.",
            switch("set-auto-update", s.auto_update, true, |s, v| s.auto_update = v, cx),
        ))
        .child(row("Status", update_status, update_action))
        // ------------------------------------------------------------ about
        .child(section("About"))
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .py_2()
                .child(icon(icons::MAIL, 20., theme::accent()))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("Freyr {VERSION}")))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(rgb(theme::muted()))
                                .child("Native mail client built with GPUI. Apache-2.0."),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(rgb(theme::muted()))
                                .child("Freyr talks only to your mail providers and GitHub (updates, release notes, extensions, and the optional anonymous user count). Adding an \"Other mail server\" account also looks up its servers: your domain's autoconfig, Thunderbird's provider database and DNS."),
                        ),
                )
                .child(button("about-site", "Website", false).on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                    cx.open_url("https://r3diance.github.io/freyr/")
                })))
                .child(
                    icon_button("about-changelog", icons::SPARKLES, "What's new", false)
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_changelog(cx))),
                ),
        );

    div()
        .id("settings-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .p_6()
        .bg(rgba(if dark { 0x00000099 } else { 0x00000040 }))
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.close_settings(cx)))
        .child(panel)
        .into_any_element()
}
