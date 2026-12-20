//! Bottom bar: quick actions, shortcut hints, unread count and sync status.

use gpui::{div, prelude::*, px, rgb, AnyElement, ClickEvent, Context};

use crate::{
    components::ui::{self, ghost_icon, ghost_labeled},
    icons::{self, icon},
    mail::{Mail, StatusKind},
    theme,
    workspace::{Compose, Refresh, Workspace},
};

pub fn render(mail: &Mail, composing: bool, cx: &Context<Workspace>) -> AnyElement {
    let hints = if composing {
        "Tab next field · Ctrl+Enter send · Esc save draft"
    } else {
        "j/k move · s star · e archive · # trash · r reply · a reply all · c compose · / search"
    };
    let unread = mail.active_account().map(|a| a.inbox_unread).unwrap_or(0);
    let (status_icon, status_color) = match mail.status.kind {
        StatusKind::Ok => (icons::CHECK, theme::success()),
        StatusKind::Busy => (icons::REFRESH, theme::accent()),
        StatusKind::Error => (icons::CLOSE, theme::danger()),
    };
    let busy = mail.is_syncing();

    div()
        .h(px(ui::STATUSBAR_H))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(ui::TOOL_GAP))
        .pl(px(ui::TOOL_PAD))
        .pr(px(ui::PAD - 4.))
        .border_t_1()
        .border_color(rgb(theme::border()))
        .text_size(px(12.))
        .child(ghost_icon("status-sync", icons::REFRESH).on_click(cx.listener(
            |this, _: &ClickEvent, w, cx| this.on_refresh(&Refresh, w, cx),
        )))
        .child(ghost_labeled("status-compose", icons::COMPOSE, "Compose").on_click(cx.listener(
            |this, _: &ClickEvent, w, cx| this.on_compose(&Compose, w, cx),
        )))
        .child(div().flex_1())
        .child(div().truncate().text_color(rgb(theme::dim())).child(hints))
        .child(ui::separator())
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .px(px(4.))
                .text_color(rgb(theme::muted()))
                .child(icon(icons::INBOX, 16., theme::icon_muted()))
                .child(format!("{unread} unread")),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .max_w(px(360.))
                .items_center()
                .gap(px(6.))
                .px(px(4.))
                .text_color(rgb(if mail.status.kind == StatusKind::Error { theme::danger() } else { theme::muted() }))
                .child(icon(if busy { icons::REFRESH } else { status_icon }, 16., if busy { theme::accent() } else { status_color }))
                .child(div().truncate().child(if busy && mail.status.kind == StatusKind::Ok {
                    "Syncing…".into()
                } else {
                    mail.status.text.clone()
                })),
        )
        .into_any_element()
}
