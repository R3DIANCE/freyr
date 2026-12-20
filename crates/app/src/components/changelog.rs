//! "What's new": live release notes from GitHub, with the update status and
//! its one action (install, restart) at the top.

use gpui::{
    div, prelude::*, px, rgb, rgba, AnyElement, ClickEvent, Context, FontWeight, MouseButton, SharedString,
};

use crate::{
    components::ui::{button, ghost_icon, icon_button},
    icons::{self, icon},
    theme,
    update::{self, Release, Version},
    updater::{UpdateState, Updater},
    workspace::Workspace,
};

/// Strips inline markdown (bold, code, links) for plain rendering.
fn inline(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('[') {
        let after = &rest[start + 1..];
        match (after.find("]("), after.find(')')) {
            (Some(mid), Some(end)) if mid < end => {
                out.push_str(&rest[..start]);
                out.push_str(&after[..mid]);
                rest = &after[end + 1..];
            }
            _ => {
                out.push_str(&rest[..=start]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out.replace("**", "").replace('`', "")
}

/// A small markdown subset: headings, bullets and paragraphs.
fn notes(text: &str) -> gpui::Div {
    let mut col = div().flex().flex_col().gap(px(6.));
    let mut empty = true;
    for raw in text.lines() {
        let line = raw.trim_end();
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with("<!--") || trimmed.starts_with("**Full Changelog**") {
            continue;
        }
        empty = false;
        col = if let Some(h) = trimmed.strip_prefix('#') {
            col.child(
                div()
                    .pt_1()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(theme::text()))
                    .child(inline(h.trim_start_matches('#').trim())),
            )
        } else if let Some(item) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            let nested = line.len() - trimmed.len() >= 2;
            col.child(
                div()
                    .flex()
                    .gap_2()
                    .when(nested, |d| d.pl_4())
                    .child(div().pt(px(7.)).child(div().size(px(4.)).rounded_full().bg(rgb(theme::accent()))))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_color(rgb(theme::muted()))
                            .line_height(px(19.))
                            .child(inline(item)),
                    ),
            )
        } else {
            col.child(div().text_color(rgb(theme::muted())).line_height(px(19.)).child(inline(trimmed)))
        };
    }
    if empty {
        col = col.child(div().text_color(rgb(theme::dim())).child("No notes for this release."));
    }
    col
}

fn pill(text: impl Into<SharedString>, fg: u32, bg: u32) -> gpui::Div {
    div()
        .px(px(7.))
        .h(px(18.))
        .flex()
        .items_center()
        .rounded_full()
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(fg))
        .bg(rgb(bg))
        .child(text.into())
}

fn release_card(ix: usize, r: &Release, cx: &Context<Workspace>) -> impl IntoElement {
    let current = Version::current();
    let url = r.url.clone();
    div()
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded_lg()
        .bg(rgb(theme::card()))
        .border_1()
        .border_color(rgb(if r.version == current { theme::border_focused() } else { theme::border() }))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(pill(format!("v{}", r.version), theme::accent_text(), theme::accent()))
                .child(div().flex_1().min_w(px(0.)).truncate().font_weight(FontWeight::SEMIBOLD).child(r.title.clone()))
                .when(r.version == current, |d| d.child(pill("Installed", theme::success(), theme::selected())))
                .when(r.version > current, |d| d.child(pill("New", theme::accent(), theme::selected())))
                .child(div().text_size(px(11.)).text_color(rgb(theme::dim())).child(r.published.clone()))
                .child(
                    ghost_icon(("release-open", ix), icons::FORWARD)
                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.open_url(&url))),
                ),
        )
        .child(notes(&r.notes))
}

/// The status strip with the single relevant action.
fn status(updater: &Updater, cx: &Context<Workspace>) -> impl IntoElement {
    let (icon_path, color, text, action): (&'static str, u32, String, Option<AnyElement>) = match &updater.state {
        UpdateState::Idle | UpdateState::Checking => (icons::REFRESH, theme::muted(), "Checking for updates…".into(), None),
        UpdateState::UpToDate => (
            icons::CHECK,
            theme::success(),
            format!("You're on the latest version, {}.", update::CURRENT),
            Some(
                button("cl-check", "Check again", false)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.updater.update(cx, |u, cx| u.check(cx))))
                    .into_any_element(),
            ),
        ),
        UpdateState::Available(r) => (
            icons::DOWNLOAD,
            theme::accent(),
            format!("Freyr {} is available.", r.version),
            Some(
                icon_button("cl-install", icons::DOWNLOAD, "Install update", true)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.updater.update(cx, |u, cx| u.install(cx))))
                    .into_any_element(),
            ),
        ),
        UpdateState::Downloading { version, progress } => (
            icons::DOWNLOAD,
            theme::accent(),
            format!("Downloading Freyr {version}… {}%", (progress * 100.0).round() as u32),
            None,
        ),
        UpdateState::Ready(v) => (
            icons::SPARKLES,
            theme::success(),
            format!("Freyr {v} is installed. It starts by itself the next time Freyr is in the tray."),
            Some(
                button("cl-restart", "Restart now", true)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.restart_for_update(cx)))
                    .into_any_element(),
            ),
        ),
        UpdateState::Failed(e) => (
            icons::CLOSE,
            theme::danger(),
            e.clone(),
            Some(
                button("cl-retry", "Try again", false)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.updater.update(cx, |u, cx| u.check(cx))))
                    .into_any_element(),
            ),
        ),
    };
    let progress = match updater.state {
        UpdateState::Downloading { progress, .. } => Some(progress),
        _ => None,
    };
    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded_md()
        .bg(rgb(theme::bg()))
        .border_1()
        .border_color(rgb(theme::border()))
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(icon(icon_path, 16., color))
                .child(div().flex_1().min_w(px(0.)).text_size(px(12.)).text_color(rgb(theme::text())).child(text))
                .children(action),
        )
        .when_some(progress, |d, p| {
            d.child(
                div().h(px(4.)).rounded_full().bg(rgb(theme::selected())).child(
                    div().h_full().rounded_full().bg(rgb(theme::accent())).w(gpui::relative(p.clamp(0.02, 1.0))),
                ),
            )
        })
}

pub fn render(ws: &Workspace, cx: &Context<Workspace>) -> AnyElement {
    let updater = ws.updater.read(cx);
    let dark = theme::is_dark();

    let body = if updater.releases.is_empty() {
        let text = match (&updater.releases_error, updater.loading) {
            (_, true) => "Loading release notes…".to_string(),
            (Some(e), false) => e.clone(),
            (None, false) => "No releases published yet.".to_string(),
        };
        div()
            .py_6()
            .flex()
            .justify_center()
            .text_color(rgb(theme::muted()))
            .child(text)
            .into_any_element()
    } else {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .children(updater.releases.iter().take(12).enumerate().map(|(ix, r)| release_card(ix, r, cx)))
            .into_any_element()
    };

    let panel = div()
        .w(px(640.))
        .max_w_full()
        .h(px(620.))
        .max_h_full()
        .flex()
        .flex_col()
        .rounded_xl()
        .bg(rgb(theme::elevated()))
        .border_1()
        .border_color(rgb(theme::border_strong()))
        .shadow_lg()
        .overflow_hidden()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .flex_col()
                .gap_3()
                .p_5()
                .border_b_1()
                .border_color(rgb(theme::border()))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .size(px(34.))
                                .flex_none()
                                .rounded_lg()
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(rgb(theme::selected()))
                                .child(icon(icons::SPARKLES, 18., theme::accent())),
                        )
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .child(div().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).child("What's new"))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(rgb(theme::muted()))
                                        .child(format!("Release notes from GitHub · installed {}", update::CURRENT)),
                                ),
                        )
                        .child(ghost_icon("changelog-close", icons::CLOSE).on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| this.close_changelog(cx),
                        ))),
                )
                .child(status(updater, cx)),
        )
        .child(div().id("changelog-scroll").flex_1().min_h(px(0.)).overflow_y_scroll().p_5().child(body))
        .child(
            div()
                .flex()
                .items_center()
                .px_5()
                .py_3()
                .border_t_1()
                .border_color(rgb(theme::border()))
                .child(div().flex_1().text_size(px(11.)).text_color(rgb(theme::dim())).child(
                    "Updates are signed and verified before they're installed.",
                ))
                .child(button("changelog-all", "All releases", false).on_click(cx.listener(
                    |_, _: &ClickEvent, _, cx| cx.open_url(&format!("https://github.com/{}/releases", update::REPO)),
                ))),
        );

    div()
        .id("changelog-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .p_6()
        .bg(rgba(if dark { 0x00000099 } else { 0x00000040 }))
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.close_changelog(cx)))
        .child(panel)
        .into_any_element()
}
