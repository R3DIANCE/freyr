//! Main title bar: mailbox title | message subject + actions | window controls.

use gpui::{div, prelude::*, px, rgb, AnyElement, ClickEvent, Context, SharedString, Window, WindowControlArea};
use mail_core::{labels, Mailbox};

use crate::{
    components::ui::{self, ghost_icon, ghost_icon_tinted, ghost_labeled},
    icons,
    mail::Mail,
    theme,
    workspace::{Archive, Forward, OpenInGmail, Reply, ToggleRead, ToggleStar, Trash, Workspace},
};

/// `hidden`: Privacy Blur is covering mail, so the subject is withheld too.
pub fn render(mail: &Mail, list_w: f32, hidden: bool, window: &Window, cx: &Context<Workspace>) -> AnyElement {
    let count = mail.visible().len();
    let selected = mail.selected_message();
    let title = match &mail.mailbox {
        Mailbox::Label(id) => mail
            .active_account()
            .and_then(|a| a.label_name(id))
            .map(|l| l.name.clone())
            .unwrap_or_else(|| "Label".into()),
        mb => mb.title(),
    };

    let list_part = div()
        .w(px(list_w))
        .flex_none()
        .h_full()
        .flex()
        .items_center()
        .gap_2()
        .pl(px(12.))
        .pr(px(6.))
        .border_r_1()
        .border_color(rgb(theme::border()))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .flex()
                .items_center()
                .gap_2()
                .window_control_area(WindowControlArea::Drag)
                .child(div().truncate().child(title))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(theme::dim()))
                        .child(count.to_string()),
                ),
        );

    let subject: SharedString = selected
        .filter(|_| !hidden)
        .map(|m| SharedString::from(crate::util::non_empty(&m.subject, "(no subject)")))
        .unwrap_or_else(|| if hidden { "Content hidden" } else { "No message selected" }.into());

    let actions = selected.map(|m| {
        let is_draft = m.is_draft();
        let in_trash = m.labels.contains(labels::TRASH);
        let in_inbox = m.labels.contains(labels::INBOX);
        let starred = m.is_starred();
        let unread = m.is_unread();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.))
            .child(
                ghost_icon_tinted(
                    "hdr-star",
                    if starred { icons::STAR_FILLED } else { icons::STAR },
                    if starred { theme::star() } else { theme::icon_muted() },
                )
                .on_click(cx.listener(|this, _: &ClickEvent, w, cx| this_dispatch(this, &ToggleStar, w, cx))),
            )
            .when(!is_draft && !in_trash, |d| {
                d.child(
                    ghost_icon("hdr-archive", if in_inbox { icons::ARCHIVE } else { icons::UNARCHIVE })
                        .on_click(cx.listener(|this, _: &ClickEvent, w, cx| this_dispatch(this, &Archive, w, cx))),
                )
            })
            .child(
                ghost_icon("hdr-unread", if unread { icons::MAIL_OPEN } else { icons::MAIL })
                    .on_click(cx.listener(|this, _: &ClickEvent, w, cx| this_dispatch(this, &ToggleRead, w, cx))),
            )
            .child(
                ghost_icon_tinted(
                    "hdr-trash",
                    if in_trash { icons::UNARCHIVE } else { icons::TRASH },
                    theme::icon_muted(),
                )
                .on_click(cx.listener(|this, _: &ClickEvent, w, cx| this_dispatch(this, &Trash, w, cx))),
            )
            .child(
                ghost_labeled(
                    "hdr-reply",
                    if is_draft { icons::DRAFTS } else { icons::REPLY },
                    if is_draft { "Edit" } else { "Reply" },
                )
                .on_click(cx.listener(|this, _: &ClickEvent, w, cx| this.on_reply(&Reply, w, cx))),
            )
            .when(!is_draft, |d| {
                d.child(
                    ghost_labeled("hdr-forward", icons::FORWARD, "Forward")
                        .on_click(cx.listener(|this, _: &ClickEvent, w, cx| this.on_forward(&Forward, w, cx))),
                )
            })
            .child(
                ghost_icon("hdr-open", icons::PANEL_RIGHT)
                    .on_click(cx.listener(|this, _: &ClickEvent, w, cx| this.on_open_in_gmail(&OpenInGmail, w, cx))),
            )
    });

    div()
        .h(px(ui::TITLEBAR_H))
        .flex_none()
        .flex()
        .items_center()
        .border_b_1()
        .border_color(rgb(theme::border()))
        .child(list_part)
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .flex()
                .items_center()
                .pl(px(12.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .h_full()
                        .flex()
                        .items_center()
                        .window_control_area(WindowControlArea::Drag)
                        .child(
                            div()
                                .truncate()
                                .text_color(rgb(if selected.is_some() { theme::text() } else { theme::dim() }))
                                .child(subject),
                        ),
                )
                .children(actions)
                .child(ui::separator())
                .child(ui::window_controls(window)),
        )
        .into_any_element()
}

/// Routes a click to the same handler the keyboard shortcut uses.
fn this_dispatch(
    this: &mut Workspace,
    action: &dyn gpui::Action,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    window.dispatch_action(action.boxed_clone(), cx);
    let _ = this;
}
