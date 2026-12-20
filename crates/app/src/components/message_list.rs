//! Middle column: search field and the message list with infinite scroll.

use gpui::{div, prelude::*, px, rgb, AnyElement, ClickEvent, Context, Focusable, FontWeight, Window};
use mail_core::{labels, Mailbox};

use crate::{
    components::ui::{self, avatar, empty_state, kbd, label_chip},
    icons::{self, icon},
    mail::Mail,
    theme, util,
    workspace::Workspace,
};

pub fn render(ws: &Workspace, mail: &Mail, window: &Window, cx: &Context<Workspace>) -> AnyElement {
    let visible = mail.visible();
    let account = mail.active_account();
    let list = mail.list_state();
    let loading = list.is_some_and(|l| l.loading);
    let has_more = list.is_some_and(|l| l.next_page.is_some());
    let outgoing = matches!(mail.mailbox, Mailbox::Sent | Mailbox::Drafts);
    let search_focused = ws.search.read(cx).is_focused(window);

    let rows = visible.iter().map(|m| {
        let selected = mail.selected.as_deref() == Some(m.id.as_str());
        let unread = m.is_unread();
        let id = m.id.clone();
        let who = if outgoing || m.is_draft() {
            format!("To: {}", util::non_empty(&m.to, "(no recipient)"))
        } else {
            util::non_empty(m.sender(), "(unknown sender)")
        };
        let user_labels: Vec<(String, Option<String>)> = m
            .labels
            .iter()
            .filter_map(|l| account.and_then(|a| a.label_name(l)))
            .take(2)
            .map(|l| (l.name.clone(), l.color.clone()))
            .collect();

        div()
            .id(gpui::ElementId::Name(format!("msg-{}", m.id).into()))
            .flex()
            .gap(px(10.))
            .px(px(ui::PAD))
            .py(px(9.))
            .cursor_pointer()
            .border_b_1()
            .border_color(rgb(theme::border()))
            .when(selected, |d| d.bg(rgb(theme::selected())))
            .when(!selected, |d| d.hover(|s| s.bg(rgb(theme::hover()))))
            .child(div().pt(px(1.)).child(avatar(m.sender(), 26.)))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .truncate()
                                    .text_color(rgb(theme::text()))
                                    .when(unread, |d| d.font_weight(FontWeight::SEMIBOLD))
                                    .child(who),
                            )
                            .when(m.is_draft() && !outgoing, |d| {
                                d.child(div().text_size(px(11.)).text_color(rgb(theme::danger())).child("Draft"))
                            })
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(px(11.))
                                    .text_color(rgb(if unread { theme::accent() } else { theme::dim() }))
                                    .child(util::short_date(m.date_ms)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .when(unread, |d| {
                                d.child(div().size(px(6.)).flex_none().rounded_full().bg(rgb(theme::accent())))
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .truncate()
                                    .text_color(rgb(if unread { theme::text() } else { theme::muted() }))
                                    .when(unread, |d| d.font_weight(FontWeight::SEMIBOLD))
                                    .child(util::non_empty(&m.subject, "(no subject)")),
                            )
                            .when(m.is_starred(), |d| d.child(icon(icons::STAR_FILLED, 12., theme::star()))),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .children(user_labels.iter().map(|(n, c)| label_chip(n, c.as_deref())))
                            .when(m.labels.contains(labels::INBOX) && mail.mailbox != Mailbox::Inbox, |d| {
                                d.child(label_chip("Inbox", None))
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .truncate()
                                    .text_size(px(12.))
                                    .text_color(rgb(theme::dim()))
                                    .child(m.snippet.clone()),
                            ),
                    ),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                let id = id.clone();
                this.mail.update(cx, |m, cx| m.select(&id, cx));
                window.focus(&this.focus_handle(cx), cx);
            }))
    });

    let empty_message = if loading {
        "Loading…".to_string()
    } else if !mail.filter.trim().is_empty() {
        format!("No matches for “{}”. Press Enter to search all mail.", mail.filter.trim())
    } else if account.is_none() {
        "No account connected yet".into()
    } else if account.is_some_and(|a| a.needs_reauth) {
        "Sign in again to load this account".into()
    } else {
        "Nothing here".into()
    };
    let is_empty = visible.is_empty();

    div()
        .w(px(ws.list_w))
        .flex_none()
        .h_full()
        .flex()
        .flex_col()
        .bg(rgb(theme::panel()))
        .border_r_1()
        .border_color(rgb(theme::border()))
        .child(
            div().px(px(ui::PAD - 8.)).py(px(8.)).border_b_1().border_color(rgb(theme::border())).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(ui::GAP))
                    .pl(px(7.))
                    .pr(px(6.))
                    .h(px(30.))
                    .rounded_sm()
                    .bg(rgb(theme::bg()))
                    .border_1()
                    .border_color(rgb(if search_focused { theme::border_focused() } else { theme::border_strong() }))
                    .text_color(rgb(theme::text()))
                    .child(icon(icons::SEARCH, 16., theme::dim()))
                    .child(div().flex_1().min_w(px(0.)).overflow_hidden().child(ws.search.clone()))
                    .child(kbd("/")),
            ),
        )
        .child(
            div()
                .id("message-list")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .track_scroll(&ws.list_scroll)
                .on_scroll(cx.listener(|this, _, _, cx| this.on_list_scrolled(cx)))
                .children(rows)
                .when(is_empty, |d| d.child(empty_state(icons::INBOX, empty_message)))
                .when(!is_empty && (loading || has_more), |d| {
                    d.child(
                        div()
                            .id("load-more")
                            .h(px(36.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(12.))
                            .text_color(rgb(theme::dim()))
                            .when(!loading, |d| d.cursor_pointer().hover(|s| s.bg(rgb(theme::hover()))))
                            .child(if loading { "Loading…" } else { "Load more" })
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.mail.update(cx, |m, cx| m.load_more(cx))
                            })),
                    )
                }),
        )
        .into_any_element()
}
