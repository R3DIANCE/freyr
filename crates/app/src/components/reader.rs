//! Reading pane. Bodies are plain text (HTML converted, no remote content).

use gpui::{div, prelude::*, px, rgb, AnyElement, ClickEvent, Context, FontWeight};
use mail_core::MessageBody;

use crate::{
    components::ui::{avatar, button, empty_state},
    icons::{self, icon},
    mail::{BodyState, Mail},
    theme, util,
    workspace::{OpenInGmail, Workspace},
};

/// Long messages are cut to keep layout fast; the full text is one click away in Gmail.
const MAX_RENDERED: usize = 120_000;

pub fn render(mail: &Mail, cx: &Context<Workspace>) -> AnyElement {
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
        Some(BodyState::Ready(body)) => render_body(body, cx),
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
                .px_8()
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

fn render_body(body: &MessageBody, cx: &Context<Workspace>) -> AnyElement {
    let truncated = body.text.len() > MAX_RENDERED;
    let text = if truncated {
        let mut end = MAX_RENDERED;
        while !body.text.is_char_boundary(end) {
            end -= 1;
        }
        &body.text[..end]
    } else {
        body.text.as_str()
    };

    // Group consecutive quoted lines into Delta-style comment cards.
    // Paragraphs are separated by blank lines.
    let mut blocks: Vec<(bool, String)> = Vec::new();
    let mut blank = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        let quoted = trimmed.starts_with('>');
        if !quoted && line.trim().is_empty() {
            blank = true;
            continue;
        }
        let content = if quoted { trimmed.trim_start_matches('>').trim_start() } else { line };
        match blocks.last_mut() {
            Some((q, s)) if *q == quoted && (quoted || !blank) => {
                s.push('\n');
                s.push_str(content);
            }
            _ => blocks.push((quoted, content.to_string())),
        }
        blank = false;
    }

    div()
        .flex()
        .flex_col()
        .gap_3()
        .text_color(rgb(theme::text()))
        .line_height(px(22.))
        .children(blocks.into_iter().filter(|(_, s)| !s.trim().is_empty()).map(|(quoted, s)| {
            div()
                .when(quoted, |d| {
                    d.relative()
                        .px_3()
                        .py_2()
                        .rounded_sm()
                        .bg(rgb(theme::card()))
                        .border_1()
                        .border_color(rgb(theme::border()))
                        .text_color(rgb(theme::muted()))
                        .child(div().absolute().top_0().bottom_0().left_0().w(px(1.)).bg(rgb(theme::comment())))
                })
                .child(s.trim_matches('\n').to_string())
        }))
        .when(truncated, |d| {
            d.child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(theme::dim()))
                    .child("This message is long; the rest is available in Gmail."),
            )
        })
        .when(!body.attachments.is_empty(), |d| {
            d.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .pt_2()
                    .children(body.attachments.iter().map(|name| {
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .px_2()
                            .h(px(26.))
                            .rounded_sm()
                            .border_1()
                            .border_color(rgb(theme::border_strong()))
                            .text_size(px(12.))
                            .child(icon(icons::DRAFTS, 12., theme::icon_muted()))
                            .child(name.clone())
                    }))
                    .child(button("attachments-gmail", "Open attachments in Gmail", false).on_click(
                        cx.listener(|this, _: &ClickEvent, w, cx| this.on_open_in_gmail(&OpenInGmail, w, cx)),
                    )),
            )
        })
        .into_any_element()
}
