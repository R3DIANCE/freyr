//! Extensions marketplace: a modal listing the live catalog, with install,
//! remove, per-extension options, and "Update to get it" for extensions that
//! need a newer Freyr.

use gpui::{
    div, prelude::*, px, rgb, rgba, AnyElement, ClickEvent, Context, FontWeight, MouseButton, SharedString,
};

use crate::{
    components::ui::{button, ghost_icon, icon_button, toggle},
    extensions::{privacy_blur, Availability, Entry, MarketTab},
    icons::{self, icon},
    theme, update,
    updater::UpdateState,
    workspace::Workspace,
};

fn chip(text: impl Into<SharedString>, fg: u32, bg: u32) -> gpui::Div {
    div()
        .flex_none()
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

fn tab(id: &'static str, label: String, on: bool, pick: MarketTab, cx: &Context<Workspace>) -> impl IntoElement {
    div()
        .id(id)
        .px_3()
        .h(px(28.))
        .flex()
        .items_center()
        .rounded_md()
        .cursor_pointer()
        .text_size(px(12.))
        .when(on, |d| d.bg(rgb(theme::selected())).text_color(rgb(theme::text())).font_weight(FontWeight::SEMIBOLD))
        .when(!on, |d| d.text_color(rgb(theme::muted())).hover(|d| d.bg(rgb(theme::hover()))))
        .child(label)
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.market.tab = pick;
            cx.notify();
        }))
}

/// Options shown under an installed extension.
fn options(ws: &Workspace, e: &Entry, cx: &Context<Workspace>) -> Option<AnyElement> {
    if e.id != privacy_blur::ID {
        return None;
    }
    let ms = ws.mail.read(cx).settings().extensions.privacy_blur.hold_ms;
    let step = |id: &'static str, path: &'static str, up: bool, enabled: bool| {
        ghost_icon(id, path).when(!enabled, |d| d.opacity(0.35)).when(enabled, |d| {
            d.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.step_privacy_hold(up, cx);
            }))
        })
    };
    Some(
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().text_size(px(12.)).child("Hold to reveal"))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(theme::muted()))
                            .child("How long to press and hold on the cover."),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .p(px(2.))
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(theme::border_strong()))
                    .child(step("hold-down", icons::MINUS, false, ms > privacy_blur::MIN_HOLD_MS))
                    .child(
                        div()
                            .w(px(56.))
                            .flex()
                            .justify_center()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(privacy_blur::format_hold(ms)),
                    )
                    .child(step("hold-up", icons::PLUS, true, ms < privacy_blur::MAX_HOLD_MS)),
            )
            .into_any_element(),
    )
}

fn action(ws: &Workspace, ix: usize, e: &Entry, installed: bool, cx: &Context<Workspace>) -> AnyElement {
    let id = e.id.clone();
    match e.availability {
        Availability::Ready if installed => toggle(("ext-toggle", ix), true)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.set_extension_installed(&id, false, cx);
            }))
            .into_any_element(),
        Availability::Ready => icon_button(("ext-install", ix), icons::DOWNLOAD, "Install", true)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.set_extension_installed(&id, true, cx);
                this.market.selected = Some(id.clone());
            }))
            .into_any_element(),
        Availability::NeedsUpdate(v) => {
            let ready = matches!(ws.updater.read(cx).state, UpdateState::Ready(_));
            button(("ext-update", ix), if ready { "Restart to get it".to_string() } else { format!("Update to {v}") }, false)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    if ready {
                        this.restart_for_update(cx);
                    } else {
                        this.close_extensions(cx);
                        this.open_changelog(cx);
                    }
                }))
                .into_any_element()
        }
        Availability::Soon => chip("Coming soon", theme::muted(), theme::selected()).into_any_element(),
    }
}

fn card(ws: &Workspace, ix: usize, e: &Entry, cx: &Context<Workspace>) -> impl IntoElement {
    let installed = ws.extension_installed(&e.id, cx);
    let expanded = ws.market.selected.as_deref() == Some(e.id.as_str());
    let id = e.id.clone();
    div()
        .id(("ext-card", ix))
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded_lg()
        .bg(rgb(theme::card()))
        .border_1()
        .border_color(rgb(if expanded { theme::border_focused() } else { theme::border() }))
        .cursor_pointer()
        .hover(|d| d.border_color(rgb(theme::border_strong())))
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            let m = &mut this.market;
            m.selected = if m.selected.as_deref() == Some(id.as_str()) { None } else { Some(id.clone()) };
            cx.notify();
        }))
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .size(px(40.))
                        .flex_none()
                        .rounded_lg()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(rgb(if installed { theme::accent() } else { theme::selected() }))
                        .child(icon(e.icon, 20., if installed { theme::accent_text() } else { theme::accent() })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(div().font_weight(FontWeight::SEMIBOLD).child(e.name.clone()))
                                .child(chip("Free", theme::success(), theme::selected()))
                                .when(!e.category.is_empty(), |d| {
                                    d.child(chip(e.category.clone(), theme::muted(), theme::selected()))
                                }),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(12.))
                                .text_color(rgb(theme::muted()))
                                .child(e.tagline.clone()),
                        )
                        .when(!e.author.is_empty(), |d| {
                            d.child(
                                div().text_size(px(11.)).text_color(rgb(theme::dim())).child(format!("by {}", e.author)),
                            )
                        }),
                )
                .child(action(ws, ix, e, installed, cx)),
        )
        .when(expanded, |d| {
            d.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .pt_3()
                    .border_t_1()
                    .border_color(rgb(theme::border()))
                    .when(!e.description.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(px(12.))
                                .line_height(px(19.))
                                .text_color(rgb(theme::muted()))
                                .child(e.description.clone()),
                        )
                    })
                    .when(installed, |d| d.children(options(ws, e, cx))),
            )
        })
}

pub fn render(ws: &Workspace, cx: &Context<Workspace>) -> AnyElement {
    let m = &ws.market;
    let dark = theme::is_dark();
    let installed_count = m.entries.iter().filter(|e| ws.extension_installed(&e.id, cx)).count();
    let shown: Vec<(usize, &Entry)> = m
        .entries
        .iter()
        .enumerate()
        .filter(|(_, e)| m.tab == MarketTab::Discover || ws.extension_installed(&e.id, cx))
        .collect();

    let body = if shown.is_empty() {
        div()
            .py_10()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .child(icon(icons::BLOCKS, 28., theme::dim()))
            .child(div().text_color(rgb(theme::muted())).child("No extensions installed yet."))
            .child(button("ext-discover", "Discover extensions", true).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.market.tab = MarketTab::Discover;
                    cx.notify();
                },
            )))
            .into_any_element()
    } else {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .when_some(m.error.as_ref().filter(|_| m.tab == MarketTab::Discover), |d, _| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(rgb(theme::bg()))
                        .text_size(px(12.))
                        .text_color(rgb(theme::muted()))
                        .child(icon(icons::GLOBE, 14., theme::warning()))
                        .child("Offline: showing the extensions included in this version."),
                )
            })
            .children(shown.into_iter().map(|(ix, e)| card(ws, ix, e, cx)))
            .into_any_element()
    };

    let panel = div()
        .w(px(680.))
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
                .gap_4()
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
                                .child(icon(icons::BLOCKS, 18., theme::accent())),
                        )
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .child(div().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).child("Extensions"))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(rgb(theme::muted()))
                                        .child("Free add-ons for Freyr. The catalog updates live."),
                                ),
                        )
                        .child(
                            ghost_icon("ext-refresh", icons::REFRESH)
                                .when(m.loading, |d| d.opacity(0.4))
                                .when(!m.loading, |d| {
                                    d.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.refresh_market(cx)))
                                }),
                        )
                        .child(ghost_icon("ext-close", icons::CLOSE).on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| this.close_extensions(cx),
                        ))),
                )
                .child(
                    div()
                        .flex()
                        .gap_1()
                        .child(tab("tab-discover", "Discover".into(), m.tab == MarketTab::Discover, MarketTab::Discover, cx))
                        .child(tab(
                            "tab-installed",
                            format!("Installed · {installed_count}"),
                            m.tab == MarketTab::Installed,
                            MarketTab::Installed,
                            cx,
                        ))
                        .child(div().flex_1())
                        .when(m.loading, |d| {
                            d.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .text_size(px(12.))
                                    .text_color(rgb(theme::dim()))
                                    .child("Loading catalog…"),
                            )
                        }),
                ),
        )
        .child(div().id("ext-scroll").flex_1().min_h(px(0.)).overflow_y_scroll().p_5().child(body))
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .px_5()
                .py_3()
                .border_t_1()
                .border_color(rgb(theme::border()))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(11.))
                        .text_color(rgb(theme::dim()))
                        .child("Extensions ship inside Freyr: installing one is instant and runs nothing downloaded."),
                )
                .child(button("ext-catalog", "Catalog on GitHub", false).on_click(cx.listener(
                    |_, _: &ClickEvent, _, cx| {
                        cx.open_url(&format!("https://github.com/{}/tree/main/extensions", update::REPO))
                    },
                ))),
        );

    div()
        .id("extensions-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .p_6()
        .bg(rgba(if dark { 0x00000099 } else { 0x00000040 }))
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.close_extensions(cx)))
        .child(panel)
        .into_any_element()
}
