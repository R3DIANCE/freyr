//! Extensions marketplace: a modal listing the live catalog, with install,
//! remove, per-extension options, and "Update to get it" for extensions that
//! need a newer Freyr.

use gpui::{
    div, prelude::*, px, rgb, rgba, AnyElement, ClickEvent, Context, FontWeight, MouseButton, SharedString,
};

use crate::{
    components::ui::{button, ghost_icon, icon_button, toggle, tooltip},
    extensions::{categories, format_date, privacy_blur, today, visible, Availability, Entry, MarketSort, MarketTab},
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

/// "♥ 12" style counter.
fn stat(path: &'static str, n: u32, color: u32) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(4.))
        .text_size(px(11.))
        .text_color(rgb(theme::muted()))
        .child(icon(path, 13., color))
        .child(n.to_string())
}

fn card(ws: &Workspace, ix: usize, e: &Entry, today: i64, cx: &Context<Workspace>) -> impl IntoElement {
    let installed = ws.extension_installed(&e.id, cx);
    let expanded = ws.market.selected.as_deref() == Some(e.id.as_str());
    let id = e.id.clone();
    let popular = e.stats.popularity() >= POPULAR_AT;
    let issue = e.issue_url();
    let mut meta = Vec::new();
    if !e.author.is_empty() {
        meta.push(format!("by {}", e.author));
    }
    if let Some(d) = e.added {
        meta.push(format!("added {}", format_date(d)));
    }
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
                        .size(px(44.))
                        .flex_none()
                        .rounded_lg()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(rgb(if installed { theme::accent() } else { theme::selected() }))
                        .child(icon(e.icon, 22., if installed { theme::accent_text() } else { theme::accent() })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(div().font_weight(FontWeight::SEMIBOLD).child(e.name.clone()))
                                .when(e.is_new(today), |d| d.child(chip("New", theme::accent_text(), theme::accent())))
                                .when(popular, |d| d.child(chip("Popular", theme::star(), theme::selected())))
                                .child(chip("Free", theme::success(), theme::selected())),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(12.))
                                .text_color(rgb(theme::muted()))
                                .child(e.tagline.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .child(stat(icons::HEART, e.stats.likes, theme::danger()))
                                .child(stat(icons::MESSAGE, e.stats.comments, theme::icon_muted()))
                                .when(!e.category.is_empty(), |d| {
                                    d.child(chip(e.category.clone(), theme::muted(), theme::selected()))
                                })
                                .when(!meta.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .truncate()
                                            .text_size(px(11.))
                                            .text_color(rgb(theme::dim()))
                                            .child(meta.join(" · ")),
                                    )
                                }),
                        ),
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
                    .when(installed, |d| d.children(options(ws, e, cx)))
                    .when_some(issue, |d, url| {
                        let discuss = url.clone();
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    icon_button(("ext-like", ix), icons::HEART, "Like on GitHub", false)
                                        .tooltip(tooltip("React with 👍 or ❤️ on its GitHub issue", None))
                                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                                            cx.stop_propagation();
                                            cx.open_url(&url);
                                        })),
                                )
                                .child(
                                    icon_button(("ext-discuss", ix), icons::MESSAGE, "Feedback", false).on_click(
                                        cx.listener(move |_, _: &ClickEvent, _, cx| {
                                            cx.stop_propagation();
                                            cx.open_url(&discuss);
                                        }),
                                    ),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(rgb(theme::dim()))
                                        .child("Counts update hourly."),
                                ),
                        )
                    }),
            )
        })
}

/// Total reactions + comments×2 from which a card shows "Popular".
const POPULAR_AT: u32 = 10;

fn sort_button(sort: MarketSort, on: bool, cx: &Context<Workspace>) -> impl IntoElement {
    div()
        .id(("ext-sort", sort as usize))
        .h(px(26.))
        .px(px(9.))
        .flex()
        .items_center()
        .gap(px(5.))
        .rounded(px(6.))
        .cursor_pointer()
        .text_size(px(12.))
        .when(on, |d| d.bg(rgb(theme::selected())).text_color(rgb(theme::text())).font_weight(FontWeight::MEDIUM))
        .when(!on, |d| d.text_color(rgb(theme::muted())).hover(|d| d.bg(rgb(theme::hover()))))
        .child(icon(sort.icon(), 14., if on { theme::accent() } else { theme::icon_muted() }))
        .child(sort.label())
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.market.sort = sort;
            cx.notify();
        }))
}

fn category_chip(ix: usize, label: String, value: Option<String>, on: bool, cx: &Context<Workspace>) -> impl IntoElement {
    div()
        .id(("ext-cat", ix))
        .h(px(24.))
        .px(px(10.))
        .flex()
        .items_center()
        .rounded_full()
        .cursor_pointer()
        .text_size(px(12.))
        .border_1()
        .when(on, |d| {
            d.bg(rgb(theme::accent())).border_color(rgb(theme::accent())).text_color(rgb(theme::accent_text()))
        })
        .when(!on, |d| {
            d.border_color(rgb(theme::border_strong()))
                .text_color(rgb(theme::muted()))
                .hover(|d| d.bg(rgb(theme::hover())).text_color(rgb(theme::text())))
        })
        .child(label)
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.market.category = value.clone();
            cx.notify();
        }))
}

pub fn render(ws: &Workspace, cx: &Context<Workspace>) -> AnyElement {
    let m = &ws.market;
    let dark = theme::is_dark();
    let today = today();
    let installed_count = m.entries.iter().filter(|e| ws.extension_installed(&e.id, cx)).count();
    let query = m.search.read(cx).text().to_string();
    let only_installed = m.tab == MarketTab::Installed;
    let order = visible(
        &m.entries,
        |e| ws.extension_installed(&e.id, cx),
        only_installed,
        m.category.as_deref(),
        &query,
        m.sort,
    );
    let cats = categories(&m.entries);
    let filtering = !query.trim().is_empty() || m.category.is_some();

    let body = if order.is_empty() {
        let (text, fix): (&str, Option<(&str, bool)>) = if filtering {
            ("No extensions match.", Some(("Clear filters", false)))
        } else if only_installed {
            ("No extensions installed yet.", Some(("Discover extensions", true)))
        } else {
            ("The catalog is empty.", None)
        };
        div()
            .py_10()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .child(icon(if filtering { icons::FUNNEL } else { icons::BLOCKS }, 28., theme::dim()))
            .child(div().text_color(rgb(theme::muted())).child(text))
            .when_some(fix, |d, (label, discover)| {
                d.child(button("ext-empty", label, true).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if discover {
                        this.market.tab = MarketTab::Discover;
                    } else {
                        this.market.category = None;
                        this.market.search.update(cx, |s, cx| s.set_text("", cx));
                    }
                    cx.notify();
                })))
            })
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
            .children(order.iter().map(|&ix| card(ws, ix, &m.entries[ix], today, cx)))
            .into_any_element()
    };

    let toolbar = div()
        .flex()
        .items_center()
        .gap_3()
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .h(px(32.))
                .flex()
                .items_center()
                .gap(px(8.))
                .pl(px(10.))
                .pr(px(6.))
                .rounded(px(7.))
                .bg(rgb(theme::bg()))
                .border_1()
                .border_color(rgb(theme::border_strong()))
                .child(icon(icons::SEARCH, 16., theme::dim()))
                .child(div().flex_1().min_w(px(0.)).overflow_hidden().child(m.search.clone()))
                .when(!query.is_empty(), |d| {
                    d.child(ghost_icon("ext-search-clear", icons::CLOSE).on_click(cx.listener(
                        |this, _: &ClickEvent, _, cx| {
                            this.market.search.update(cx, |s, cx| s.set_text("", cx));
                        },
                    )))
                }),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(2.))
                .p(px(3.))
                .rounded(px(8.))
                .border_1()
                .border_color(rgb(theme::border()))
                .children(MarketSort::ALL.iter().map(|&s| sort_button(s, m.sort == s, cx))),
        );

    let filters = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(icon(icons::FUNNEL, 14., theme::icon_muted()))
        .child(category_chip(0, "All".into(), None, m.category.is_none(), cx))
        .children(cats.into_iter().enumerate().map(|(i, c)| {
            let on = m.category.as_deref() == Some(c.as_str());
            category_chip(i + 1, c.clone(), Some(c), on, cx)
        }))
        .child(div().flex_1())
        .child(
            div()
                .text_size(px(12.))
                .text_color(rgb(theme::dim()))
                .child(match order.len() {
                    1 => "1 extension".to_string(),
                    n => format!("{n} extensions"),
                }),
        );

    let panel = div()
        .w(px(760.))
        .max_w_full()
        .h(px(680.))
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
                                .size(px(36.))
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
                                        .child("Free add-ons for Freyr. The catalog and likes update live."),
                                ),
                        )
                        .when(m.loading, |d| {
                            d.child(div().text_size(px(12.)).text_color(rgb(theme::dim())).child("Loading…"))
                        })
                        .child(
                            ghost_icon("ext-refresh", icons::REFRESH)
                                .tooltip(tooltip("Refresh catalog", None))
                                .when(m.loading, |d| d.opacity(0.4))
                                .when(!m.loading, |d| {
                                    d.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.refresh_market(cx)))
                                }),
                        )
                        .child(
                            ghost_icon("ext-close", icons::CLOSE)
                                .tooltip(tooltip("Close", Some("Esc")))
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close_extensions(cx))),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap_1()
                        .child(tab("tab-discover", "Discover".into(), m.tab == MarketTab::Discover, MarketTab::Discover, cx))
                        .child(tab(
                            "tab-installed",
                            format!("Installed · {installed_count}"),
                            only_installed,
                            MarketTab::Installed,
                            cx,
                        )),
                )
                .child(toolbar)
                .child(filters),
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
