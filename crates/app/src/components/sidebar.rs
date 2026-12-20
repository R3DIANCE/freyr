//! Left column: title-bar tools, account switcher, mailboxes and labels.

use gpui::{div, prelude::*, px, rgb, AnyElement, ClickEvent, Context};
use mail_core::Mailbox;

use crate::{
    components::ui::{self, avatar, count_badge, ghost_icon, sidebar_row, sidebar_section, tooltip},
    icons::{self, icon},
    mail::{Mail, SignIn},
    theme,
    workspace::{AddAccount, Compose, FocusSearch, OpenSettings, Refresh, ToggleTheme, Workspace},
};

fn mailbox_icon(m: &Mailbox) -> &'static str {
    match m {
        Mailbox::Inbox => icons::INBOX,
        Mailbox::Starred => icons::STAR,
        Mailbox::Sent => icons::SEND,
        Mailbox::Drafts => icons::DRAFTS,
        Mailbox::AllMail => icons::ARCHIVE,
        Mailbox::Spam => icons::CLOSE,
        Mailbox::Trash => icons::TRASH,
        Mailbox::Label(_) => icons::TAG,
        Mailbox::Search(_) => icons::SEARCH,
    }
}

pub fn render(ws: &Workspace, mail: &Mail, cx: &Context<Workspace>) -> AnyElement {
    let updater = ws.updater.read(cx);
    let update_available = updater.update_available();
    let update_ready = matches!(updater.state, crate::updater::UpdateState::Ready(_));
    let privacy_on = ws.extension_installed(crate::extensions::privacy_blur::ID, cx);
    let covered = ws.privacy_covered(cx);
    let account = mail.active_account();
    let account_label = account.map(|a| a.account.label().to_string()).unwrap_or_else(|| "Add an account".into());
    let needs_reauth = account.is_some_and(|a| a.needs_reauth);

    let mailboxes = Mailbox::SYSTEM.iter().enumerate().map(|(ix, mb)| {
        let active = &mail.mailbox == mb;
        let unread = match mb {
            Mailbox::Inbox => account.map(|a| a.inbox_unread).unwrap_or(0),
            _ => 0,
        };
        let mb2 = mb.clone();
        sidebar_row(("mailbox", ix), mailbox_icon(mb), None, mb.title(), active)
            .when(unread > 0, |d| d.child(count_badge(unread, true)))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                let mb = mb2.clone();
                this.mail.update(cx, |m, cx| m.set_mailbox(mb, cx));
            }))
    });

    let labels = account.map(|a| a.labels.clone()).unwrap_or_default();
    let label_rows = labels.into_iter().enumerate().map(|(ix, label)| {
        let mb = Mailbox::Label(label.id.clone());
        let active = mail.mailbox == mb;
        let color = theme::label_color(&label.name, label.color.as_deref());
        sidebar_row(("label", ix), icons::TAG, Some(color), label.name.clone(), active).on_click(
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                let mb = mb.clone();
                this.mail.update(cx, |m, cx| m.set_mailbox(mb, cx));
            }),
        )
    });

    let has_labels = account.is_some_and(|a| !a.labels.is_empty());
    let signing_in = matches!(mail.sign_in, SignIn::Waiting(_));

    let account_menu = ws.account_menu.then(|| {
        div()
            .mx(px(6.))
            .mb(px(4.))
            .py(px(4.))
            .flex_none()
            .rounded_md()
            .bg(rgb(theme::elevated()))
            .border_1()
            .border_color(rgb(theme::border()))
            .children(mail.accounts.iter().enumerate().map(|(ix, acc)| {
                let active = ix == mail.active;
                div()
                    .id(("account", ix))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px(px(8.))
                    .h(px(30.))
                    .cursor_pointer()
                    .when(active, |d| d.bg(rgb(theme::selected())))
                    .hover(|s| s.bg(rgb(theme::hover())))
                    .child(avatar(acc.account.label(), 18.))
                    .child(div().flex_1().min_w(px(0.)).truncate().child(acc.account.email.clone()))
                    .when(acc.needs_reauth, |d| d.child(icon(icons::REFRESH, 12., theme::danger())))
                    .when(acc.inbox_unread > 0, |d| d.child(count_badge(acc.inbox_unread, false)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.account_menu = false;
                        this.mail.update(cx, |m, cx| m.switch_account(ix, cx));
                    }))
            }))
            .child(div().my(px(4.)).h(px(1.)).bg(rgb(theme::border())))
            .child(
                sidebar_row("account-add", icons::MAIL, None, "Add account", false)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.on_add_account(&AddAccount, window, cx)
                    })),
            )
            .when(!mail.accounts.is_empty(), |d| {
                let active = mail.active;
                let email = mail.active_account().map(|a| a.id().to_string()).unwrap_or_default();
                let provider = mail.active_account().map(|a| a.account.provider).unwrap_or_default();
                d.child(
                    sidebar_row("account-reauth", icons::REFRESH, None, "Sign in again", false).on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.account_menu = false;
                            this.reauth(email.clone(), provider, cx);
                        }),
                    ),
                )
                .child(
                    sidebar_row(
                        "account-remove",
                        icons::TRASH,
                        Some(theme::danger()),
                        "Remove this account",
                        false,
                    )
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.account_menu = false;
                        this.mail.update(cx, |m, cx| m.remove_account(active, cx));
                    })),
                )
            })
    });

    div()
        .w(px(ui::SIDEBAR_W))
        .flex_none()
        .h_full()
        .flex()
        .flex_col()
        .bg(rgb(theme::sidebar()))
        .border_r_1()
        .border_color(rgb(theme::border()))
        .child(
            div()
                .h(px(ui::TITLEBAR_H))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(2.))
                .pl(px(8.))
                .pr(px(6.))
                .child(icon(icons::MAIL, 15., theme::accent()))
                .child(ui::drag_space())
                .child(
                    ghost_icon("sidebar-compose", icons::COMPOSE)
                        .tooltip(tooltip("Compose", Some("C")))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.on_compose(&Compose, window, cx)
                        })),
                )
                .child(
                    ghost_icon("sidebar-search", icons::SEARCH)
                        .tooltip(tooltip("Search", Some("/")))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.on_focus_search(&FocusSearch, window, cx)
                        })),
                )
                .child(
                    ghost_icon("theme-toggle", if theme::is_dark() { icons::SUN } else { icons::MOON })
                        .tooltip(tooltip(if theme::is_dark() { "Light theme" } else { "Dark theme" }, Some("T")))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.on_toggle_theme(&ToggleTheme, window, cx)
                        })),
                )
                .child(
                    ghost_icon("sync", icons::REFRESH)
                        .tooltip(tooltip("Refresh", None))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.on_refresh(&Refresh, window, cx))),
                )
                .when(privacy_on, |d| {
                    d.child(
                        ghost_icon("sidebar-conceal", if covered { icons::EYE_OFF } else { icons::EYE })
                            .tooltip(tooltip(if covered { "Content hidden: hold on it to reveal" } else { "Hide content" }, None))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.conceal(cx))),
                    )
                })
                .child(
                    ghost_icon("sidebar-extensions", icons::BLOCKS)
                        .tooltip(tooltip("Extensions", Some(if cfg!(target_os = "macos") { "⌘⇧X" } else { "Ctrl+Shift+X" })))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_extensions(cx))),
                )
                .child(
                    ghost_icon("sidebar-settings", icons::SETTINGS)
                        .tooltip(tooltip("Settings", Some(if cfg!(target_os = "macos") { "⌘," } else { "Ctrl+," })))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.on_open_settings(&OpenSettings, window, cx)
                        })),
                ),
        )
        .child(
            div()
                .id("account-row")
                .h(px(32.))
                .flex_none()
                .flex()
                .items_center()
                .gap_2()
                .pl(px(10.))
                .pr(px(6.))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(theme::hover())))
                .child(if account.is_some() {
                    avatar(&account_label, 20.)
                } else {
                    icon(icons::MAIL, 16., theme::accent()).into_any_element()
                })
                .child(div().flex_1().min_w(px(0.)).truncate().child(account_label.clone()))
                .when(needs_reauth, |d| d.child(icon(icons::REFRESH, 13., theme::danger())))
                .when(mail.accounts.len() > 1, |d| {
                    d.child(count_badge(mail.accounts.len() as u64, false))
                })
                .child(icon(icons::SWITCH, 14., theme::icon_muted()))
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    if this.mail.read(cx).accounts.is_empty() {
                        return this.on_add_account(&crate::workspace::AddAccount, window, cx);
                    }
                    this.account_menu = !this.account_menu;
                    cx.notify();
                })),
        )
        .children(account_menu)
        .child(div().h(px(1.)).flex_none().bg(rgb(theme::border())))
        .child(
            div()
                .id("sidebar-scroll")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .child(sidebar_section("Mailboxes"))
                .children(mailboxes)
                .when(has_labels, |d| d.child(sidebar_section("Labels")))
                .children(label_rows),
        )
        .child(
            div()
                .h(px(ui::STATUSBAR_H))
                .flex_none()
                .flex()
                .items_center()
                .gap_2()
                .px(px(10.))
                .border_t_1()
                .border_color(rgb(theme::border()))
                .text_color(rgb(theme::muted()))
                .child(icon(icons::CHECK, 14., theme::success()))
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .text_size(px(12.))
                        .child(if signing_in {
                            "Waiting for browser…".to_string()
                        } else {
                            format!(
                                "{} account{}",
                                mail.accounts.len(),
                                if mail.accounts.len() == 1 { "" } else { "s" }
                            )
                        }),
                )
                .when(update_ready, |d| {
                    d.child(
                        ui::button("sb-restart", "Restart to update", true)
                            .h(px(22.))
                            .text_size(px(11.))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.restart_for_update(cx))),
                    )
                })
                .child(
                    div()
                        .flex_none()
                        .text_size(px(11.))
                        .text_color(rgb(theme::dim()))
                        .child(format!("v{}", ui::VERSION)),
                )
                .child(
                    div()
                        .relative()
                        .child(
                            ui::ghost_icon_tinted(
                                "sb-changelog",
                                icons::SPARKLES,
                                if update_available { theme::accent() } else { theme::icon_muted() },
                            )
                            .tooltip(ui::tooltip("What's new", None))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_changelog(cx))),
                        )
                        .when(update_available, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .top(px(3.))
                                    .right(px(3.))
                                    .size(px(7.))
                                    .rounded_full()
                                    .bg(rgb(theme::accent()))
                                    .border_1()
                                    .border_color(rgb(theme::sidebar())),
                            )
                        }),
                ),
        )
        .into_any_element()
}
