//! Settings: tabs down the left (General, Notifications, Privacy, Extensions,
//! Updates, About), a quick search across every setting, and a scrollbar on
//! the content when it doesn't fit.

use gpui::{
    div, prelude::*, px, rgb, rgba, AnyElement, ClickEvent, Context, Entity, FontWeight, MouseButton, SharedString,
};
use mail_store::{NotificationSound, Settings, ThemePreference};

use crate::{
    components::{
        scrollbar::{scroll_area, ScrollState},
        text_input::TextInput,
        ui::{button, ghost_icon, icon_button, toggle, VERSION},
    },
    desktop,
    icons::{self, icon},
    mail::Mail,
    theme,
    updater::UpdateState,
    workspace::Workspace,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    General,
    Notifications,
    Privacy,
    Extensions,
    Updates,
    About,
}

impl Tab {
    pub const ALL: [Tab; 6] = [Tab::General, Tab::Notifications, Tab::Privacy, Tab::Extensions, Tab::Updates, Tab::About];

    pub fn label(self) -> &'static str {
        match self {
            Tab::General => "General",
            Tab::Notifications => "Notifications",
            Tab::Privacy => "Privacy",
            Tab::Extensions => "Extensions",
            Tab::Updates => "Updates",
            Tab::About => "About",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Tab::General => icons::SETTINGS,
            Tab::Notifications => icons::BELL,
            Tab::Privacy => icons::EYE_OFF,
            Tab::Extensions => icons::BLOCKS,
            Tab::Updates => icons::DOWNLOAD,
            Tab::About => icons::MAIL,
        }
    }

    fn blurb(self) -> &'static str {
        match self {
            Tab::General => "Theme, the tray and starting with your computer.",
            Tab::Notifications => "How Freyr tells you about new mail.",
            Tab::Privacy => "What leaves your computer, and what doesn't.",
            Tab::Extensions => "Free add-ons from the marketplace.",
            Tab::Updates => "Signed updates from GitHub Releases.",
            Tab::About => "Version, licence and where Freyr connects.",
        }
    }

    /// Settings opened on a tab by name (`FREYR_SETTINGS=privacy` in the demo).
    #[cfg(any(test, feature = "demo"))]
    pub fn from_name(name: &str) -> Option<Tab> {
        Tab::ALL.into_iter().find(|t| t.label().eq_ignore_ascii_case(name.trim()))
    }
}

/// Which tab is open, the search field and the content's scroll position.
pub struct SettingsState {
    pub tab: Tab,
    pub search: Entity<TextInput>,
    pub scroll: ScrollState,
}

impl SettingsState {
    pub fn new(cx: &mut Context<Workspace>) -> Self {
        Self {
            tab: Tab::General,
            search: cx.new(|cx| TextInput::new("Search settings", false, cx)),
            scroll: ScrollState::new(),
        }
    }

    pub fn query(&self, cx: &gpui::App) -> String {
        self.search.read(cx).text().trim().to_string()
    }
}

/// Whether every word of `query` appears in `haystack` (case-insensitive), so
/// "sound new" finds "Play a sound when new mail arrives".
pub fn matches(query: &str, haystack: &str) -> bool {
    let haystack = haystack.to_lowercase();
    query.to_lowercase().split_whitespace().all(|w| haystack.contains(w))
}

/// One setting: where it lives, the words search looks at, and how it draws.
struct Item {
    tab: Tab,
    words: String,
    element: AnyElement,
}

fn item(tab: Tab, words: impl Into<String>, element: impl IntoElement) -> Item {
    Item { tab, words: format!("{} {}", tab.label(), words.into()), element: element.into_any_element() }
}

/// A labelled row with a control on the right.
fn row(title: &'static str, detail: impl Into<SharedString>, control: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap_4()
        .py(px(10.))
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

/// A row as a searchable item; `keywords` are extra words people might search for.
fn setting(
    tab: Tab,
    title: &'static str,
    detail: impl Into<SharedString>,
    keywords: &str,
    control: impl IntoElement,
) -> Item {
    let detail = detail.into();
    item(tab, format!("{title} {detail} {keywords}"), row(title, detail, control))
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
        .flex_none()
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

/// Every setting, in display order.
fn items(ws: &Workspace, mail: &Mail, cx: &Context<Workspace>) -> Vec<Item> {
    let s = mail.settings();
    let has_tray = ws.has_tray();
    let dark = theme::is_dark();
    let (update_status, update_action) = update_row(ws, cx);
    let mut out = vec![
        // ---------------------------------------------------------- general
        setting(
            Tab::General,
            "Theme",
            "Delta's dark or light palette. Press T to switch.",
            "dark light appearance colour color mode",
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
        ),
        setting(
            Tab::General,
            "Close to tray",
            if has_tray {
                "Closing the window keeps Freyr running in the tray and checking for mail."
            } else {
                "Not available: this desktop has no system tray."
            },
            "minimize background window quit",
            switch("close-to-tray", s.close_to_tray && has_tray, has_tray, |s, v| s.close_to_tray = v, cx),
        ),
        setting(
            Tab::General,
            "Open at login",
            "Start Freyr in the tray when you sign in to your computer.",
            "startup autostart boot launch",
            switch("open-at-login", s.open_at_login, desktop::autostart::supported(), |s, v| s.open_at_login = v, cx),
        ),
        // ---------------------------------------------------- notifications
        setting(
            Tab::Notifications,
            "Desktop notifications",
            "Announce new mail while Freyr isn't the active window.",
            "alerts popup toast banner",
            switch("notifications", s.notifications, true, |s, v| s.notifications = v, cx),
        ),
        setting(
            Tab::Notifications,
            "Show sender and subject",
            "Turn off to show only a message count on screen.",
            "preview privacy content",
            switch(
                "notification-preview",
                s.notification_preview,
                s.notifications,
                |s, v| s.notification_preview = v,
                cx,
            ),
        ),
        setting(
            Tab::Notifications,
            "Sound",
            "Play a sound when new mail arrives.",
            "audio chime mute",
            switch("sound", s.sound, true, |s, v| s.sound = v, cx),
        ),
        item(
            Tab::Notifications,
            "Sound choice new mail notify chime test audio",
            row(
                "Which sound",
                "Pick one to hear it, or test a full notification.",
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .when(!s.sound, |d| d.opacity(0.4))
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
                    .child(icon_button("sound-test", icons::VOLUME, "Test", false).on_click(cx.listener(
                        |this, _: &ClickEvent, _, cx| this.test_notification(cx),
                    ))),
            ),
        ),
        // ---------------------------------------------------------- privacy
        setting(
            Tab::Privacy,
            "Count me in the public user count",
            "One anonymous request to GitHub per hour, with no identifiers or data. Freyr's only telemetry.",
            "telemetry analytics ping tracking statistics",
            switch("set-usage-ping", s.usage_ping, true, |s, v| s.usage_ping = v, cx),
        ),
        item(
            Tab::Privacy,
            "Where Freyr connects network servers github autoconfig dns privacy",
            row(
                "Where Freyr connects",
                "Only your mail providers and GitHub (updates, release notes, extensions, the optional user count). \
                 Adding an \"Other mail server\" account also looks up its servers: your domain's autoconfig, \
                 Thunderbird's provider database and DNS. Passwords and tokens stay in your system keychain.",
                div(),
            ),
        ),
        // ------------------------------------------------------- extensions
        setting(
            Tab::Extensions,
            "Extensions",
            format!("{} installed. Free add-ons like Privacy Blur.", s.extensions.installed.len()),
            "add-ons plugins marketplace privacy blur",
            icon_button("open-extensions", icons::BLOCKS, "Browse", false)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_extensions(cx))),
        ),
        // ---------------------------------------------------------- updates
        setting(
            Tab::Updates,
            "Install updates automatically",
            "Signed updates download in the background and apply on the next restart.",
            "auto update upgrade version",
            switch("set-auto-update", s.auto_update, true, |s, v| s.auto_update = v, cx),
        ),
        setting(Tab::Updates, "Status", update_status, "check update version latest", update_action),
    ];
    out.push(item(
        Tab::About,
        format!("Freyr {VERSION} version licence license apache website changelog what's new"),
        div()
            .flex()
            .items_center()
            .gap_3()
            .py(px(10.))
            .child(icon(icons::MAIL, 22., theme::accent()))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("Freyr {VERSION}")))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(theme::muted()))
                            .child("Native mail client built with GPUI. Apache-2.0."),
                    ),
            )
            .child(button("about-site", "Website", false).on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                cx.open_url("https://r3diance.github.io/freyr/")
            })))
            .child(
                icon_button("about-changelog", icons::SPARKLES, "What's new", false)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_changelog(cx))),
            ),
    ));
    out
}

fn update_row(ws: &Workspace, cx: &Context<Workspace>) -> (String, AnyElement) {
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
}

fn group_title(text: &'static str) -> gpui::Div {
    div()
        .pt_4()
        .pb_1()
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(theme::dim()))
        .child(text.to_uppercase())
}

pub fn render(ws: &Workspace, mail: &Mail, cx: &Context<Workspace>) -> AnyElement {
    let dark = theme::is_dark();
    let state = &ws.settings;
    let query = state.query(cx);
    let searching = !query.is_empty();
    let all = items(ws, mail, cx);
    let count = |tab: Tab| all.iter().filter(|i| i.tab == tab && matches(&query, &i.words)).count();
    let counts: Vec<(Tab, usize)> = Tab::ALL.iter().map(|&t| (t, count(t))).collect();

    // ------------------------------------------------------------- tabs
    let nav = div()
        .w(px(184.))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(2.))
        .p_2()
        .border_r_1()
        .border_color(rgb(theme::border()))
        .children(counts.iter().map(|&(tab, n)| {
            let active = !searching && tab == state.tab;
            let empty = searching && n == 0;
            div()
                .id(("settings-tab", tab as usize))
                .flex()
                .items_center()
                .gap_2()
                .h(px(32.))
                .px_2()
                .rounded_md()
                .cursor_pointer()
                .when(active, |d| d.bg(rgb(theme::selected())))
                .when(!active, |d| d.hover(|d| d.bg(rgb(theme::hover()))))
                .when(empty, |d| d.opacity(0.45))
                .child(icon(tab.icon(), 15., if active { theme::accent() } else { theme::icon_muted() }))
                .child(
                    div()
                        .flex_1()
                        .text_color(rgb(if active { theme::text() } else { theme::muted() }))
                        .child(tab.label()),
                )
                .when(searching && n > 0, |d| {
                    d.child(
                        div()
                            .px(px(6.))
                            .rounded_full()
                            .bg(rgb(theme::selected()))
                            .text_size(px(11.))
                            .text_color(rgb(theme::accent()))
                            .child(n.to_string()),
                    )
                })
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open_settings_tab(tab, cx)))
        }));

    // ---------------------------------------------------------- content
    let mut body = div().flex().flex_col().px_5().pb_5().pr(px(26.));
    if searching {
        let mut any = false;
        let mut current = None;
        for i in all.into_iter().filter(|i| matches(&query, &i.words)) {
            if current != Some(i.tab) {
                current = Some(i.tab);
                body = body.child(group_title(i.tab.label()));
            }
            body = body.child(i.element);
            any = true;
        }
        if !any {
            body = body.child(
                div()
                    .pt_8()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_2()
                    .text_color(rgb(theme::muted()))
                    .child(icon(icons::SEARCH, 22., theme::icon_muted()))
                    .child(format!("No settings match “{query}”.")),
            );
        }
    } else {
        body = body.child(
            div()
                .pt_4()
                .pb_2()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(state.tab.label()))
                .child(div().text_size(px(12.)).text_color(rgb(theme::muted())).child(state.tab.blurb())),
        );
        let tab = state.tab;
        body = body.children(all.into_iter().filter(|i| i.tab == tab).map(|i| i.element));
    }

    // ----------------------------------------------------------- header
    let header = div()
        .flex()
        .items_center()
        .gap_3()
        .px_4()
        .h(px(52.))
        .flex_none()
        .border_b_1()
        .border_color(rgb(theme::border()))
        .child(icon(icons::SETTINGS, 18., theme::accent()))
        .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child("Settings"))
        .child(div().flex_1())
        .child(
            div()
                .w(px(260.))
                .h(px(30.))
                .px_2()
                .flex()
                .items_center()
                .gap_2()
                .rounded_md()
                .bg(rgb(theme::panel()))
                .border_1()
                .border_color(rgb(theme::border_strong()))
                .child(icon(icons::SEARCH, 13., theme::icon_muted()))
                .child(div().flex_1().min_w(px(0.)).overflow_hidden().child(state.search.clone()))
                .when(searching, |d| {
                    d.child(ghost_icon("settings-search-clear", icons::CLOSE).on_click(cx.listener(
                        |this, _: &ClickEvent, _, cx| {
                            this.settings.search.update(cx, |s, cx| s.set_text("", cx));
                        },
                    )))
                }),
        )
        .child(ghost_icon("settings-close", icons::CLOSE).on_click(cx.listener(
            |this, _: &ClickEvent, _, cx| this.close_settings(cx),
        )));

    let panel = div()
        .id("settings-panel")
        .w(px(780.))
        .max_w_full()
        .h(px(560.))
        .max_h_full()
        .rounded_lg()
        .overflow_hidden()
        .bg(rgb(theme::elevated()))
        .border_1()
        .border_color(rgb(theme::border_strong()))
        .shadow_lg()
        .flex()
        .flex_col()
        // Clicks inside the panel must not reach the backdrop.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(header)
        .child(
            div()
                .flex()
                .flex_1()
                .min_h(px(0.))
                .child(nav)
                .child(div().flex_1().min_w(px(0.)).h_full().child(scroll_area("settings-scroll", &state.scroll, body))),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_matches_every_word_in_any_order() {
        let words = "Notifications Sound Play a sound when new mail arrives. audio chime mute";
        assert!(matches("sound", words));
        assert!(matches("NEW sound", words));
        assert!(matches("  chime  ", words));
        assert!(matches("notif", words));
        assert!(!matches("sound tray", words));
        assert!(matches("", words), "an empty query shows everything");
    }

    #[test]
    fn tabs_are_found_by_name() {
        assert_eq!(Tab::from_name("privacy"), Some(Tab::Privacy));
        assert_eq!(Tab::from_name(" Updates "), Some(Tab::Updates));
        assert_eq!(Tab::from_name("nope"), None);
        assert_eq!(Tab::ALL.len(), 6);
    }
}
