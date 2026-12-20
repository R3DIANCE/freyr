//! New message / reply / forward / draft editor. Closing with content saves a
//! Gmail draft; the window stays open until a send actually succeeds.

use gpui::{
    actions, div, prelude::*, px, rgb, rgba, App, Context, Entity, EventEmitter, FocusHandle,
    Focusable, FontWeight, Subscription, Window,
};
use mail_core::{parse_recipients, MessageSummary, OutgoingMessage};

use crate::{
    components::{
        text_input::{InputEvent, TextInput},
        ui,
    },
    icons::{self, icon},
    mail::Mail,
    theme, util,
};

actions!(composer, [SendMessage, CloseComposer, DiscardMessage, NextField, PrevField]);

pub enum ComposerEvent {
    Closed,
}

#[derive(Default)]
pub struct ComposeInit {
    pub to: String,
    pub cc: String,
    pub subject: String,
    pub body: String,
    pub thread_id: Option<String>,
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
    /// Set when editing a message from the Drafts mailbox.
    pub source_message: Option<String>,
    pub caret_at_start: bool,
}

impl ComposeInit {
    pub fn reply(m: &MessageSummary, body: Option<&str>, me: &str, all: bool) -> Self {
        let mut to = vec![if m.from_addr.is_empty() { m.from_name.clone() } else { m.from_addr.clone() }];
        let mut cc = Vec::new();
        if all {
            to.extend(addresses(&m.to));
            cc.extend(addresses(&m.cc));
        }
        let not_me = |a: &String| !a.eq_ignore_ascii_case(me);
        let mut seen = std::collections::HashSet::new();
        let to: Vec<String> = to
            .into_iter()
            .filter(not_me)
            .filter(|a| seen.insert(a.to_lowercase()))
            .collect();
        let cc: Vec<String> = cc
            .into_iter()
            .filter(not_me)
            .filter(|a| seen.insert(a.to_lowercase()))
            .collect();
        let subject = if m.subject.to_lowercase().starts_with("re:") {
            m.subject.clone()
        } else {
            format!("Re: {}", m.subject)
        };
        let quoted: String = body
            .unwrap_or(&m.snippet)
            .lines()
            .map(|l| if l.starts_with('>') { format!(">{l}\n") } else { format!("> {l}\n") })
            .collect();
        let mut references = m.references.clone();
        if let Some(id) = &m.message_id {
            if !references.contains(id) {
                references.push(id.clone());
            }
        }
        Self {
            to: to.join(", "),
            cc: cc.join(", "),
            subject,
            body: format!("\n\nOn {}, {} wrote:\n{}", util::long_date(m.date_ms), m.sender(), quoted),
            thread_id: Some(m.thread_id.clone()),
            in_reply_to: m.message_id.clone(),
            references,
            source_message: None,
            caret_at_start: true,
        }
    }

    pub fn forward(m: &MessageSummary, body: Option<&str>) -> Self {
        let subject = if m.subject.to_lowercase().starts_with("fwd:") {
            m.subject.clone()
        } else {
            format!("Fwd: {}", m.subject)
        };
        Self {
            subject,
            body: format!(
                "\n\n---------- Forwarded message ----------\nFrom: {} <{}>\nDate: {}\nSubject: {}\nTo: {}\n\n{}",
                m.from_name,
                m.from_addr,
                util::long_date(m.date_ms),
                m.subject,
                m.to,
                body.unwrap_or(&m.snippet)
            ),
            caret_at_start: true,
            ..Default::default()
        }
    }

    pub fn edit_draft(m: &MessageSummary, body: Option<&str>) -> Self {
        Self {
            to: m.to.clone(),
            cc: m.cc.clone(),
            subject: m.subject.clone(),
            body: body.unwrap_or_default().to_string(),
            thread_id: Some(m.thread_id.clone()).filter(|t| !t.is_empty()),
            in_reply_to: None,
            references: m.references.clone(),
            source_message: Some(m.id.clone()),
            caret_at_start: false,
        }
    }
}

/// Addresses from a display list; pieces that don't parse are skipped.
fn addresses(list: &str) -> Vec<String> {
    list.split(',')
        .filter_map(|piece| parse_recipients(piece).ok())
        .flatten()
        .collect()
}

pub struct Composer {
    mail: Entity<Mail>,
    account_id: String,
    to: Entity<TextInput>,
    cc: Entity<TextInput>,
    subject: Entity<TextInput>,
    body: Entity<TextInput>,
    show_cc: bool,
    thread_id: Option<String>,
    in_reply_to: Option<String>,
    references: Vec<String>,
    draft_id: Option<String>,
    source_message: Option<String>,
    dirty: bool,
    sending: bool,
    error: Option<String>,
    focus_handle: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ComposerEvent> for Composer {}

impl Focusable for Composer {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Composer {
    pub fn new(
        mail: Entity<Mail>,
        account_id: String,
        init: ComposeInit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let make = |placeholder: &str, multiline: bool, text: &str, cx: &mut Context<Self>| {
            let text = text.to_string();
            let placeholder = placeholder.to_string();
            cx.new(move |cx| {
                let mut input = TextInput::new(placeholder, multiline, cx);
                input.set_text(text, cx);
                input
            })
        };
        let to = make("Recipients", false, &init.to, cx);
        let cc = make("Cc", false, &init.cc, cx);
        let subject = make("Subject", false, &init.subject, cx);
        let body = make("Write your message…", true, &init.body, cx);
        if init.caret_at_start {
            body.update(cx, |b, cx| b.move_to_start(cx));
        }
        let mut subs = Vec::new();
        for input in [&to, &cc, &subject, &body] {
            subs.push(cx.subscribe(input, |this, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Changed) {
                    this.dirty = true;
                    this.error = None;
                    cx.notify();
                }
            }));
        }
        let first = if init.to.is_empty() { to.focus_handle(cx) } else { body.focus_handle(cx) };
        window.focus(&first, cx);
        Self {
            mail,
            account_id,
            show_cc: !init.cc.is_empty(),
            to,
            cc,
            subject,
            body,
            thread_id: init.thread_id,
            in_reply_to: init.in_reply_to,
            references: init.references,
            draft_id: None,
            source_message: init.source_message,
            dirty: false,
            sending: false,
            error: None,
            focus_handle: cx.focus_handle(),
            _subscriptions: subs,
        }
    }

    fn is_empty(&self, cx: &App) -> bool {
        [&self.to, &self.cc, &self.subject, &self.body]
            .iter()
            .all(|i| i.read(cx).text().trim().is_empty())
    }

    fn message(&self, strict: bool, cx: &App) -> Result<OutgoingMessage, String> {
        let parse = |input: &Entity<TextInput>| {
            let text = input.read(cx).text().to_string();
            match parse_recipients(&text) {
                Ok(list) => Ok(list),
                Err(e) if strict => Err(e),
                Err(_) => Ok(addresses(&text)),
            }
        };
        Ok(OutgoingMessage {
            to: parse(&self.to)?,
            cc: parse(&self.cc)?,
            subject: self.subject.read(cx).text().trim().to_string(),
            body: self.body.read(cx).text().to_string(),
            thread_id: self.thread_id.clone(),
            in_reply_to: self.in_reply_to.clone(),
            references: self.references.clone(),
        })
    }

    fn send(&mut self, _: &SendMessage, window: &mut Window, cx: &mut Context<Self>) {
        if self.sending {
            return;
        }
        let msg = match self.message(true, cx) {
            Ok(m) => m,
            Err(e) => {
                self.error = Some(e);
                cx.notify();
                return;
            }
        };
        if msg.to.is_empty() && msg.cc.is_empty() {
            self.error = Some("Add at least one recipient".into());
            window.focus(&self.to.focus_handle(cx), cx);
            cx.notify();
            return;
        }
        self.sending = true;
        self.error = None;
        let account = self.account_id.clone();
        let draft = self.draft_id.clone();
        // A draft opened from the Drafts mailbox: resolve its id, then send it.
        let source = self.source_message.clone();
        let task = self.mail.update(cx, |mail, cx| {
            if draft.is_none() && source.is_some() {
                let save = mail.save_draft(&account, msg.clone(), None, source, cx);
                let mail_entity = cx.entity();
                cx.spawn(async move |_, cx| {
                    let d = save.await?;
                    let send = mail_entity
                        .update(cx, |mail, cx| mail.send(&account, msg, Some(d.draft_id), cx));
                    send.await
                })
            } else {
                mail.send(&account, msg, draft, cx)
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.sending = false;
                match result {
                    Ok(()) => cx.emit(ComposerEvent::Closed),
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Close, keeping edits as a Gmail draft.
    fn close(&mut self, _: &CloseComposer, _: &mut Window, cx: &mut Context<Self>) {
        if self.sending {
            return;
        }
        if self.dirty && !self.is_empty(cx) {
            if let Ok(msg) = self.message(false, cx) {
                let (account, draft, source) =
                    (self.account_id.clone(), self.draft_id.clone(), self.source_message.clone());
                self.mail
                    .update(cx, |mail, cx| mail.save_draft(&account, msg, draft, source, cx))
                    .detach();
            }
        }
        cx.emit(ComposerEvent::Closed);
    }

    fn discard(&mut self, _: &DiscardMessage, _: &mut Window, cx: &mut Context<Self>) {
        if self.sending {
            return;
        }
        let (account, draft, source) =
            (self.account_id.clone(), self.draft_id.clone(), self.source_message.clone());
        self.mail.update(cx, |mail, cx| mail.discard_draft(&account, draft, source, cx));
        cx.emit(ComposerEvent::Closed);
    }

    fn fields(&self, cx: &App) -> Vec<FocusHandle> {
        let mut f = vec![self.to.focus_handle(cx)];
        if self.show_cc {
            f.push(self.cc.focus_handle(cx));
        }
        f.push(self.subject.focus_handle(cx));
        f.push(self.body.focus_handle(cx));
        f
    }

    fn cycle(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let fields = self.fields(cx);
        let n = fields.len();
        let current = fields.iter().position(|h| h.contains_focused(window, cx));
        let next = match (current, back) {
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
            (None, _) => 0,
        };
        window.focus(&fields[next], cx);
    }

    fn next_field(&mut self, _: &NextField, window: &mut Window, cx: &mut Context<Self>) {
        self.cycle(false, window, cx);
    }

    fn prev_field(&mut self, _: &PrevField, window: &mut Window, cx: &mut Context<Self>) {
        self.cycle(true, window, cx);
    }

    fn row(label: &'static str, input: &Entity<TextInput>) -> gpui::Div {
        div()
            .flex()
            .items_center()
            .gap_3()
            .px_5()
            .h(px(40.))
            .flex_none()
            .border_b_1()
            .border_color(rgb(theme::border()))
            .text_size(px(ui::UI_FONT_SIZE))
            .child(div().w(px(56.)).flex_none().text_color(rgb(theme::dim())).child(label))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .text_color(rgb(theme::text()))
                    .child(input.clone()),
            )
    }
}

impl Render for Composer {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let subject = self.subject.read(cx).text().trim().to_string();
        let title = if subject.is_empty() { "New message".to_string() } else { subject };
        let from = self.account_id.clone();

        div()
            .id("compose-overlay")
            .key_context("Composer")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::send))
            .on_action(cx.listener(Self::close))
            .on_action(cx.listener(Self::discard))
            .on_action(cx.listener(Self::next_field))
            .on_action(cx.listener(Self::prev_field))
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x0000_0099))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .w(px(720.))
                    .h(px(560.))
                    .max_h_full()
                    .flex()
                    .flex_col()
                    .rounded_lg()
                    .overflow_hidden()
                    .bg(rgb(theme::elevated()))
                    .border_1()
                    .border_color(rgb(theme::border()))
                    .shadow_lg()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_5()
                            .h(px(44.))
                            .flex_none()
                            .bg(rgb(theme::panel()))
                            .border_b_1()
                            .border_color(rgb(theme::border()))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(theme::text()))
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(theme::dim()))
                                    .child(format!("from {from}")),
                            )
                            .child(ui::ghost_icon("compose-close", icons::CLOSE).on_click(cx.listener(
                                |this, _, window, cx| this.close(&CloseComposer, window, cx),
                            ))),
                    )
                    .child(
                        Self::row("To", &self.to).when(!self.show_cc, |d| {
                            d.child(
                                div()
                                    .id("show-cc")
                                    .px(px(6.))
                                    .rounded_sm()
                                    .cursor_pointer()
                                    .text_size(px(12.))
                                    .text_color(rgb(theme::dim()))
                                    .hover(|s| s.bg(rgb(theme::hover())))
                                    .child("Cc")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.show_cc = true;
                                        window.focus(&this.cc.focus_handle(cx), cx);
                                        cx.notify();
                                    })),
                            )
                        }),
                    )
                    .when(self.show_cc, |d| d.child(Self::row("Cc", &self.cc)))
                    .child(Self::row("Subject", &self.subject))
                    .child(
                        div()
                            .id("compose-body")
                            .flex_1()
                            .min_h(px(0.))
                            .overflow_y_scroll()
                            .px_5()
                            .py_4()
                            .text_size(px(ui::UI_FONT_SIZE))
                            .line_height(px(22.))
                            .text_color(rgb(theme::text()))
                            .child(self.body.clone()),
                    )
                    .when_some(self.error.clone(), |d, e| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .px_5()
                                .py_2()
                                .flex_none()
                                .text_size(px(12.))
                                .text_color(rgb(theme::danger()))
                                .child(icon(icons::CLOSE, 12., theme::danger()))
                                .child(e),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_5()
                            .h(px(52.))
                            .flex_none()
                            .border_t_1()
                            .border_color(rgb(theme::border()))
                            .child(
                                ui::icon_button(
                                    "send",
                                    icons::SEND,
                                    if self.sending { "Sending…" } else { "Send" },
                                    true,
                                )
                                .when(self.sending, |d| d.opacity(0.6))
                                .on_click(cx.listener(|this, _, window, cx| this.send(&SendMessage, window, cx))),
                            )
                            .child(ui::kbd("Ctrl+Enter"))
                            .child(div().flex_1())
                            .child(
                                ui::icon_button("discard", icons::TRASH, "Discard", false).on_click(
                                    cx.listener(|this, _, window, cx| this.discard(&DiscardMessage, window, cx)),
                                ),
                            )
                            .child(ui::button("save-draft", "Save draft", false).on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.dirty = true;
                                    this.close(&CloseComposer, window, cx)
                                },
                            ))),
                    ),
            )
    }
}
