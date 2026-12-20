//! Reading pane: header plus the selectable body (`reader_body`). Bodies are
//! plain text (HTML converted); remote images load only on request.

use gpui::{div, prelude::*, px, rgb, AnyElement, ClickEvent, Context, Entity, FontWeight};

use crate::{
    components::{
        reader_body::ReaderBody,
        ui::{self, avatar, button, empty_state},
    },
    icons::{self, icon},
    mail::{BodyState, Mail},
    theme, util,
    workspace::{OpenInGmail, Workspace},
};

pub fn render(mail: &Mail, body_view: &Entity<ReaderBody>, cx: &Context<Workspace>) -> AnyElement {
    if mail.accounts.is_empty() {
        // Setup was skipped: point the way back to it.
        return div()
            .flex_1()
            .h_full()
            .bg(rgb(theme::bg()))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .child(icon(icons::MAIL, 28., theme::dim()))
            .child(div().text_color(rgb(theme::muted())).child("Connect a mail account to get started"))
            .child(
                crate::components::ui::icon_button("reader-add-account", icons::MAIL, "Add account", true).on_click(
                    cx.listener(|this, _: &gpui::ClickEvent, window, cx| {
                        this.on_add_account(&crate::workspace::AddAccount, window, cx)
                    }),
                ),
            )
            .into_any_element();
    }
    let Some(m) = mail.selected_message() else {
        return div()
            .flex_1()
            .h_full()
            .bg(rgb(theme::bg()))
            .child(empty_state(icons::MAIL, "Select a message to read"))
            .into_any_element();
    };
    let account = mail.active_account();
    let labels: Vec<_> = m
        .labels
        .iter()
        .filter_map(|l| account.and_then(|a| a.label_name(l)))
        .map(|l| (l.name.clone(), l.color.clone()))
        .collect();

    let body: AnyElement = match mail.body(&m.id) {
        Some(BodyState::Ready(_)) => body_view.clone().into_any_element(),
        Some(BodyState::Failed(err)) => div()
            .flex()
            .flex_col()
            .gap_3()
            .text_color(rgb(theme::danger()))
            .child(format!("Could not load this message: {err}"))
            .child(button("reader-open-gmail", "Open in Gmail", false).on_click(cx.listener(
                |this, _: &ClickEvent, w, cx| this.on_open_in_gmail(&OpenInGmail, w, cx),
            )))
            .into_any_element(),
        _ => div()
            .text_color(rgb(theme::dim()))
            .child(if m.snippet.is_empty() { "Loading…".to_string() } else { format!("{}…", m.snippet) })
            .into_any_element(),
    };

    div()
        .flex_1()
        .min_w(px(0.))
        .h_full()
        .flex()
        .flex_col()
        .bg(rgb(theme::bg()))
        .child(
            div()
                .id(gpui::ElementId::Name(format!("reader-{}", m.id).into()))
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .px(px(ui::READER_PAD))
                .py_6()
                .child(
                    div()
                        .max_w(px(780.))
                        .flex()
                        .flex_col()
                        .gap_5()
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_3()
                                .child(
                                    div()
                                        .text_size(px(22.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(theme::text()))
                                        .child(util::non_empty(&m.subject, "(no subject)")),
                                )
                                .children(labels.iter().map(|(n, c)| crate::components::ui::label_chip(n, c.as_deref()))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .child(avatar(m.sender(), 40.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .flex()
                                                .gap_2()
                                                .items_baseline()
                                                .child(
                                                    div()
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(rgb(theme::text()))
                                                        .child(util::non_empty(&m.from_name, &m.from_addr)),
                                                )
                                                .when(!m.from_name.is_empty(), |d| {
                                                    d.child(
                                                        div()
                                                            .text_size(px(12.))
                                                            .text_color(rgb(theme::dim()))
                                                            .child(format!("<{}>", m.from_addr)),
                                                    )
                                                }),
                                        )
                                        .child(
                                            div()
                                                .truncate()
                                                .text_size(px(12.))
                                                .text_color(rgb(theme::muted()))
                                                .child(format!("to {}", util::non_empty(&m.to, "(no recipient)"))),
                                        )
                                        .when(!m.cc.is_empty(), |d| {
                                            d.child(
                                                div()
                                                    .truncate()
                                                    .text_size(px(12.))
                                                    .text_color(rgb(theme::muted()))
                                                    .child(format!("cc {}", m.cc)),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .text_size(px(12.))
                                        .text_color(rgb(theme::dim()))
                                        .child(util::long_date(m.date_ms)),
                                ),
                        )
                        .child(body),
                ),
        )
        .into_any_element()
}
