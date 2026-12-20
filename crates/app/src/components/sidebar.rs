//! Left column: title-bar tools, account switcher, mailboxes and labels.

use std::time::Duration;

use gpui::{div, prelude::*, px, rgb, Animation, AnimationExt, AnyElement, ClickEvent, Context, Div, ElementId, Stateful};
use mail_core::Mailbox;

use crate::{
    components::ui::{self, avatar, count_badge, ghost_icon, sidebar_row, sidebar_section, tooltip},
    icons::{self, icon},
    mail::{Mail, SignIn},
    theme,
    workspace::{AddAccount, Compose, FocusSearch, OpenSettings, Refresh, ToggleTheme, Workspace},
};

const EXT_KEYS: &str = if cfg!(target_os = "macos") { "⌘+⇧+X" } else { "Ctrl+Shift+X" };
const SETTINGS_KEYS: &str = if cfg!(target_os = "macos") { "⌘+," } else { "Ctrl+," };
const SIDEBAR_KEYS: &str = if cfg!(target_os = "macos") { "⌘+B" } else { "Ctrl+B" };

/// The collapse / expand button, top-left in both the full sidebar and the rail.
fn toggle_button(collapsed: bool, cx: &Context<Workspace>) -> Stateful<Div> {
    ghost_icon("sidebar-toggle", icons::PANEL_LEFT)
        .tooltip(tooltip(if collapsed { "Expand sidebar" } else { "Collapse sidebar" }, Some(SIDEBAR_KEYS)))
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_sidebar(cx)))
}

/// A square rail button: icon only, highlighted when active.
fn rail_button(id: impl Into<ElementId>, path: &'static str, color: Option<u32>, active: bool) -> Stateful<Div> {
    div()
        .id(id)
        .relative()
        .size(px(34.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(7.))
        .cursor_pointer()
        .when(active, |d| d.bg(rgb(theme::selected())))
        .when(!active, |d| d.hover(|s| s.bg(rgb(theme::hover()))))
        .child(icon(path, ui::ICON, color.unwrap_or(if active { theme::text() } else { theme::icon_muted() })))
}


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

    // Plain rows in the sidebar itself, styled like the mailbox list.
    let account_menu = ws.account_menu.then(|| {
        div()
            .pb(px(6.))
            .flex_none()
            .children(mail.accounts.iter().enumerate().map(|(ix, acc)| {
                let active = ix == mail.active;
                div()
                    .id(("account", ix))
                    .flex()
                    .items_center()
                    .gap(px(ui::GAP))
                    .pl(px(ui::PAD + 1.))
                    .pr(px(ui::PAD))
                    .h(px(28.))
                    .cursor_pointer()
                    .when(active, |d| d.bg(rgb(theme::selected())))
                    .when(!active, |d| d.hover(|s| s.bg(rgb(theme::hover()))))
                    .child(avatar(acc.account.label(), 16.))
                    .child(div().flex_1().min_w(px(0.)).truncate().child(acc.account.email.clone()))
                    .when(acc.needs_reauth, |d| d.child(icon(icons::REFRESH, 12., theme::danger())))
                    .when(acc.inbox_unread > 0, |d| d.child(count_badge(acc.inbox_unread, false)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.account_menu = false;
                        this.mail.update(cx, |m, cx| m.switch_account(ix, cx));
                    }))
            }))
            .child(div().h(px(4.)))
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

    let content = if ws.sidebar_collapsed {
        rail(mail, update_available, privacy_on, covered, cx)
    } else {
        full_sidebar(ws, mail, cx, account_menu, mailboxes, label_rows, has_labels, signing_in, update_ready, update_available, privacy_on, covered, &account_label, account.is_some(), needs_reauth)
    };
    let to = ws.sidebar_width_now();
    let (anim_id, from) = ws.sidebar_anim;
    div()
        .w(px(to))
        .flex_none()
        .h_full()
        .overflow_hidden()
        .bg(rgb(theme::sidebar()))
        .border_r_1()
        .border_color(rgb(theme::border()))
        .child(content)
        .with_animation(
            ("sidebar-anim", anim_id),
            Animation::new(Duration::from_millis(if anim_id == 0 { 1 } else { 240 })).with_easing(gpui::ease_in_out),
            move |d, t| d.w(px(from + (to - from) * t)),
        )
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn full_sidebar(
    ws: &Workspace,
    mail: &Mail,
    cx: &Context<Workspace>,
    account_menu: Option<impl IntoElement>,
    mailboxes: impl Iterator<Item = impl IntoElement>,
    label_rows: impl Iterator<Item = impl IntoElement>,
    has_labels: bool,
    signing_in: bool,
    update_ready: bool,
    update_available: bool,
    privacy_on: bool,
    covered: bool,
    account_label: &str,
    has_account: bool,
    needs_reauth: bool,
) -> AnyElement {
    let account_label = account_label.to_string();
    // Fixed width, so the contents slide rather than reflow while the container animates.
    div()
        .w(px(ws.sidebar_w))
        .h_full()
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(ui::TITLEBAR_H))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(ui::TOOL_GAP))
                .pl(px(ui::TOOL_PAD))
                .pr(px(ui::TOOL_PAD))
                .child(toggle_button(false, cx))
                .child(
                    ghost_icon("sidebar-compose", icons::COMPOSE)
                        .tooltip(tooltip("Compose", Some("C")))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.on_compose(&Compose, window, cx)
                        })),
                )
                .child(ui::drag_space())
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
                        .tooltip(tooltip("Extensions", Some(EXT_KEYS)))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_extensions(cx))),
                )
                .child(
                    ghost_icon("sidebar-settings", icons::SETTINGS)
                        .tooltip(tooltip("Settings", Some(SETTINGS_KEYS)))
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
                .gap(px(ui::GAP))
                .pl(px(ui::PAD - 1.))
                .pr(px(ui::PAD))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(theme::hover())))
                .child(if has_account {
                    avatar(&account_label, 20.)
                } else {
                    icon(icons::MAIL, 16., theme::accent()).into_any_element()
                })
                .child(div().flex_1().min_w(px(0.)).truncate().child(account_label.clone()))
                .when(needs_reauth, |d| d.child(icon(icons::REFRESH, 13., theme::danger())))
                .when(mail.accounts.len() > 1, |d| {
                    d.child(count_badge(mail.accounts.len() as u64, false))
                })
                .child(icon(icons::SWITCH, 16., theme::icon_muted()))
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
                .gap(px(ui::GAP))
                .pl(px(ui::PAD + 1.))
                .pr(px(ui::TOOL_PAD))
                .border_t_1()
                .border_color(rgb(theme::border()))
                .text_color(rgb(theme::muted()))
                .child(icon(icons::CHECK, 16., theme::success()))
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

/// The collapsed sidebar: one column of icons with tooltips. Labels are left out.
fn rail(
    mail: &Mail,
    update_available: bool,
    privacy_on: bool,
    covered: bool,
    cx: &Context<Workspace>,
) -> AnyElement {
    let account = mail.active_account();
    let mailboxes = Mailbox::SYSTEM.iter().enumerate().map(|(ix, mb)| {
        let active = &mail.mailbox == mb;
        let unread = match mb {
            Mailbox::Inbox => account.map(|a| a.inbox_unread).unwrap_or(0),
            _ => 0,
        };
        let mb2 = mb.clone();
        let tip = if unread > 0 { format!("{} · {unread} unread", mb.title()) } else { mb.title() };
        rail_button(("rail-mailbox", ix), mailbox_icon(mb), None, active)
            .tooltip(tooltip(tip, None))
            .when(unread > 0, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px(6.))
                        .right(px(6.))
                        .size(px(7.))
                        .rounded_full()
                        .bg(rgb(theme::accent()))
                        .border_1()
                        .border_color(rgb(theme::sidebar())),
                )
            })
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                let mb = mb2.clone();
                this.mail.update(cx, |m, cx| m.set_mailbox(mb, cx));
            }))
    });
    let account_label = account.map(|a| a.account.label().to_string()).unwrap_or_else(|| "Add an account".into());
    let divider = || div().my(px(6.)).w(px(24.)).h(px(1.)).flex_none().bg(rgb(theme::border()));

    div()
        .w(px(ui::RAIL_W))
        .h_full()
        .flex()
        .flex_col()
        .items_center()
        .child(
            // Same spot as in the full sidebar, so the button doesn't move.
            div()
                .w_full()
                .h(px(ui::TITLEBAR_H))
                .flex_none()
                .flex()
                .items_center()
                .pl(px(ui::TOOL_PAD))
                .child(toggle_button(true, cx)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(ui::TOOL_GAP))
                .pt(px(4.))
                .child(
                    rail_button("rail-compose", icons::COMPOSE, None, false)
                        .tooltip(tooltip("Compose", Some("C")))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.on_compose(&Compose, window, cx))),
                )
                .child(
                    rail_button("rail-search", icons::SEARCH, None, false)
                        .tooltip(tooltip("Search", Some("/")))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.on_focus_search(&FocusSearch, window, cx)
                        })),
                )
                .child(
                    div()
                        .id("rail-account")
                        .size(px(34.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(7.))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(theme::hover())))
                        .child(if account.is_some() {
                            avatar(&account_label, 22.)
                        } else {
                            icon(icons::MAIL, ui::ICON, theme::accent()).into_any_element()
                        })
                        .tooltip(tooltip(format!("{account_label} · switch account"), None))
                        // Accounts need room: expand and open the switcher.
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            if this.mail.read(cx).accounts.is_empty() {
                                return this.on_add_account(&AddAccount, window, cx);
                            }
                            this.toggle_sidebar(cx);
                            this.account_menu = true;
                        })),
                ),
        )
        .child(divider())
        .child(
            div()
                .id("rail-scroll")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(ui::TOOL_GAP))
                .children(mailboxes),
        )
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(ui::TOOL_GAP))
                .py(px(6.))
                .border_t_1()
                .border_color(rgb(theme::border()))
                .child(
                    rail_button("rail-theme", if theme::is_dark() { icons::SUN } else { icons::MOON }, None, false)
                        .tooltip(tooltip(if theme::is_dark() { "Light theme" } else { "Dark theme" }, Some("T")))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.on_toggle_theme(&ToggleTheme, window, cx)
                        })),
                )
                .child(
                    rail_button("rail-sync", icons::REFRESH, None, false)
                        .tooltip(tooltip("Refresh", None))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.on_refresh(&Refresh, window, cx))),
                )
                .when(privacy_on, |d| {
                    d.child(
                        rail_button("rail-conceal", if covered { icons::EYE_OFF } else { icons::EYE }, None, false)
                            .tooltip(tooltip(if covered { "Content hidden: hold on it to reveal" } else { "Hide content" }, None))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.conceal(cx))),
                    )
                })
                .child(
                    rail_button("rail-extensions", icons::BLOCKS, None, false)
                        .tooltip(tooltip("Extensions", Some(EXT_KEYS)))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_extensions(cx))),
                )
                .child(
                    rail_button("rail-settings", icons::SETTINGS, None, false)
                        .tooltip(tooltip("Settings", Some(SETTINGS_KEYS)))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.on_open_settings(&OpenSettings, window, cx)
                        })),
                )
                .child(
                    rail_button(
                        "rail-changelog",
                        icons::SPARKLES,
                        Some(if update_available { theme::accent() } else { theme::icon_muted() }),
                        false,
                    )
                    .tooltip(tooltip(format!("What's new · v{}", ui::VERSION), None))
                    .when(update_available, |d| {
                        d.child(
                            div()
                                .absolute()
                                .top(px(6.))
                                .right(px(6.))
                                .size(px(7.))
                                .rounded_full()
                                .bg(rgb(theme::accent()))
                                .border_1()
                                .border_color(rgb(theme::sidebar())),
                        )
                    })
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_changelog(cx))),
                ),
        )
        .into_any_element()
}
