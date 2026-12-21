//! Root view: owns the mail model, the search field and the composer, maps
//! actions to model calls and lays out the components.

use std::{sync::mpsc, time::Duration};

use gpui::{
    actions, div, prelude::*, px, rgb, App, Context, CursorStyle, Entity, FocusHandle, Focusable, KeyBinding,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PathPromptOptions, ScrollHandle, Subscription, Task, Window,
};
use mail_core::{Mailbox, ProviderKind};

use crate::{
    components::{
        composer::{self, ComposeInit, Composer, ComposerEvent},
        changelog, extensions as market, message_list,
        reader_body::{self, ReaderBody}, reader, settings, sidebar, status_bar,
        text_input::{self, InputEvent, TextInput},
        settings::SettingsState,
        setup::{SetupPage, SetupState},
        titlebar, ui, welcome,
    },
    desktop::{
        self,
        tray::{Tray, TrayCommand},
    },
    extensions::{privacy_blur::{self, Privacy}, Market},
    mail::{BodyState, Mail, MailEvent},
    theme, update,
    updater::{UpdateState, Updater},
};

/// How long "Other mail server" may spend finding the servers before asking.
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(8);

actions!(
    mail,
    [
        SelectNext, SelectPrev, ToggleStar, ToggleRead, Archive, Trash, ReportSpam, Reply,
        ReplyAll, Forward, Compose, FocusSearch, Cancel, ToggleTheme, Refresh, AddAccount,
        NextAccount, OpenInGmail, GotoInbox, OpenSettings, OpenExtensions, ToggleSidebar, Quit,
    ]
);

/// Ctrl on Windows/Linux, Cmd on macOS.
macro_rules! sec {
    ($key:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $key)
        } else {
            concat!("ctrl-", $key)
        }
    };
}

pub fn bind_keys(cx: &mut App) {
    let m = Some("Mail && !TextInput");
    let ti = Some("TextInput");
    cx.bind_keys([
        // Global (also while typing)
        KeyBinding::new(sec!("n"), Compose, Some("Mail")),
        KeyBinding::new(sec!("f"), FocusSearch, Some("Mail")),
        KeyBinding::new(sec!("r"), Refresh, Some("Mail")),
        KeyBinding::new(sec!("q"), Quit, None),
        KeyBinding::new(sec!(","), OpenSettings, Some("Mail")),
        KeyBinding::new(sec!("shift-x"), OpenExtensions, Some("Mail")),
        KeyBinding::new(sec!("b"), ToggleSidebar, Some("Mail")),
        KeyBinding::new(sec!("c"), reader_body::CopySelection, Some("ReaderBody")),
        KeyBinding::new(sec!("a"), reader_body::SelectAllText, Some("ReaderBody")),
        KeyBinding::new("escape", Cancel, Some("Mail")),
        KeyBinding::new("down", SelectNext, Some("Mail")),
        KeyBinding::new("up", SelectPrev, Some("Mail")),
        KeyBinding::new("ctrl-tab", NextAccount, Some("Mail")),
        // Single-key shortcuts, only when not typing
        KeyBinding::new("j", SelectNext, m),
        KeyBinding::new("k", SelectPrev, m),
        KeyBinding::new("s", ToggleStar, m),
        KeyBinding::new("u", ToggleRead, m),
        KeyBinding::new("e", Archive, m),
        KeyBinding::new("#", Trash, m),
        KeyBinding::new("shift-3", Trash, m),
        KeyBinding::new("delete", Trash, m),
        KeyBinding::new("!", ReportSpam, m),
        KeyBinding::new("r", Reply, m),
        KeyBinding::new("a", ReplyAll, m),
        KeyBinding::new("f", Forward, m),
        KeyBinding::new("c", Compose, m),
        KeyBinding::new("/", FocusSearch, m),
        KeyBinding::new("t", ToggleTheme, m),
        KeyBinding::new("g", GotoInbox, m),
        KeyBinding::new("o", OpenInGmail, m),
        // Composer
        KeyBinding::new(sec!("enter"), composer::SendMessage, Some("Composer")),
        KeyBinding::new("escape", composer::CloseComposer, Some("Composer")),
        KeyBinding::new("tab", composer::NextField, Some("Composer")),
        KeyBinding::new("shift-tab", composer::PrevField, Some("Composer")),
        // Text editing
        KeyBinding::new("backspace", text_input::Backspace, ti),
        KeyBinding::new("delete", text_input::Delete, ti),
        KeyBinding::new("left", text_input::Left, ti),
        KeyBinding::new("right", text_input::Right, ti),
        KeyBinding::new("up", text_input::Up, ti),
        KeyBinding::new("down", text_input::Down, ti),
        KeyBinding::new("shift-left", text_input::SelectLeft, ti),
        KeyBinding::new("shift-right", text_input::SelectRight, ti),
        KeyBinding::new("shift-up", text_input::SelectUp, ti),
        KeyBinding::new("shift-down", text_input::SelectDown, ti),
        KeyBinding::new("home", text_input::Home, ti),
        KeyBinding::new("end", text_input::End, ti),
        KeyBinding::new("shift-home", text_input::SelectHome, ti),
        KeyBinding::new("shift-end", text_input::SelectEnd, ti),
        KeyBinding::new("enter", text_input::Newline, ti),
        // Shift+Enter is a line break too (no text event arrives for it).
        KeyBinding::new("shift-enter", text_input::Newline, ti),
        KeyBinding::new("shift-backspace", text_input::Backspace, ti),
        KeyBinding::new(sec!("a"), text_input::SelectAll, ti),
        KeyBinding::new(sec!("v"), text_input::Paste, ti),
        KeyBinding::new(sec!("c"), text_input::Copy, ti),
        KeyBinding::new(sec!("x"), text_input::Cut, ti),
        KeyBinding::new("shift-insert", text_input::Paste, ti),
        KeyBinding::new(sec!("z"), text_input::Undo, ti),
        KeyBinding::new(sec!("shift-z"), text_input::Redo, ti),
    ]);
    #[cfg(target_os = "macos")]
    cx.bind_keys([
        KeyBinding::new("alt-left", text_input::WordLeft, ti),
        KeyBinding::new("alt-right", text_input::WordRight, ti),
        KeyBinding::new("alt-shift-left", text_input::SelectWordLeft, ti),
        KeyBinding::new("alt-shift-right", text_input::SelectWordRight, ti),
        KeyBinding::new("cmd-left", text_input::Home, ti),
        KeyBinding::new("cmd-right", text_input::End, ti),
        KeyBinding::new("cmd-shift-left", text_input::SelectHome, ti),
        KeyBinding::new("cmd-shift-right", text_input::SelectEnd, ti),
        KeyBinding::new("alt-backspace", text_input::DeleteWordLeft, ti),
        KeyBinding::new("alt-delete", text_input::DeleteWordRight, ti),
        KeyBinding::new("cmd-backspace", text_input::DeleteToLineStart, ti),
    ]);
    #[cfg(not(target_os = "macos"))]
    cx.bind_keys([
        KeyBinding::new("ctrl-left", text_input::WordLeft, ti),
        KeyBinding::new("ctrl-right", text_input::WordRight, ti),
        KeyBinding::new("ctrl-shift-left", text_input::SelectWordLeft, ti),
        KeyBinding::new("ctrl-shift-right", text_input::SelectWordRight, ti),
        KeyBinding::new("ctrl-backspace", text_input::DeleteWordLeft, ti),
        KeyBinding::new("ctrl-delete", text_input::DeleteWordRight, ti),
        KeyBinding::new("ctrl-y", text_input::Redo, ti),
        KeyBinding::new("ctrl-insert", text_input::Copy, ti),
        KeyBinding::new("shift-delete", text_input::Cut, ti),
    ]);
}

pub struct Workspace {
    pub mail: Entity<Mail>,
    pub search: Entity<TextInput>,
    pub composer: Option<Entity<Composer>>,
    pub account_menu: bool,
    pub welcome_step: usize,
    pub setup: SetupState,
    /// Account count at the last frame: a new account closes the setup screen.
    accounts_seen: usize,
    pub list_scroll: ScrollHandle,
    pub settings_open: bool,
    pub settings: SettingsState,
    pub changelog_open: bool,
    pub market: Market,
    pub privacy: Privacy,
    pub updater: Entity<Updater>,
    pub reader_body: Entity<ReaderBody>,
    /// Current pane widths, and which divider is being dragged.
    pub sidebar_w: f32,
    pub list_w: f32,
    resizing: Option<Pane>,
    /// Icon-only sidebar; the animation id changes on every toggle and
    /// remembers the width it started from.
    pub sidebar_collapsed: bool,
    pub sidebar_anim: (usize, f32),
    tray: Option<Tray>,
    /// Another launch asked this instance to come to the front.
    show_requests: Option<mpsc::Receiver<()>>,
    focus_handle: FocusHandle,
    _subscriptions: Vec<Subscription>,
    _desktop_poll: Option<Task<()>>,
    _usage_ping: Option<Task<()>>,
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Workspace {
    pub fn new(show_requests: Option<mpsc::Receiver<()>>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        #[cfg(feature = "demo")]
        let mail = cx.new(Mail::demo);
        #[cfg(not(feature = "demo"))]
        let mail = cx.new(Mail::new);
        let search = cx.new(|cx| TextInput::new("Search mail", false, cx));
        let setup = SetupState::new(cx);
        let (setup_email, setup_password) = (setup.email.clone(), setup.password.clone());
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        desktop::notify::register();
        let tray = Tray::new();
        let staging = dirs::config_dir().unwrap_or_else(std::env::temp_dir).join("Freyr").join("updates");
        let auto_update = mail.read(cx).settings().auto_update;
        let sidebar_collapsed = mail.read(cx).settings().sidebar_open == Some(false);
        let (sidebar_w, list_w) = {
            let s = mail.read(cx).settings();
            (
                ui::pane_width(s.sidebar_width.unwrap_or(ui::SIDEBAR_W), ui::SIDEBAR_RANGE, f32::MAX),
                ui::pane_width(s.list_width.unwrap_or(ui::LIST_W), ui::LIST_RANGE, f32::MAX),
            )
        };
        let updater = cx.new(|cx| Updater::new(staging, auto_update, cx));
        let subs = vec![
            cx.observe(&updater, |_, _, cx| cx.notify()),
            // Privacy Blur covers mail again as soon as the window loses focus.
            cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() && this.privacy.revealed {
                    this.conceal(cx);
                }
            }),
            cx.observe(&mail, |this, mail, cx| {
                this.scroll_selection_into_view(cx);
                let unread = mail.read(cx).total_unread();
                if let Some(tray) = this.tray.as_mut() {
                    tray.set_unread(unread);
                }
                cx.notify();
            }),
            cx.subscribe_in(&mail, window, |this, _, ev: &MailEvent, window, cx| match ev {
                MailEvent::NewMail { account, items } => this.on_new_mail(account, items, window, cx),
            }),
            cx.subscribe_in(&search, window, |this, search, ev: &InputEvent, window, cx| {
                let text = search.read(cx).text().to_string();
                match ev {
                    InputEvent::Changed => this.mail.update(cx, |m, cx| {
                        m.filter = text;
                        cx.notify();
                    }),
                    InputEvent::Submit => {
                        let q = text.trim().to_string();
                        if !q.is_empty() {
                            search.update(cx, |s, cx| s.set_text("", cx));
                            this.mail.update(cx, |m, cx| {
                                m.filter.clear();
                                m.set_mailbox(Mailbox::Search(q), cx)
                            });
                            window.focus(&this.focus_handle, cx);
                        }
                    }
                }
            }),
            // Typing an address on the generic form picks the matching preset.
            cx.subscribe(&setup_email, |this, email, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Changed) && this.setup.preset.is_custom() {
                    let text = email.read(cx).text().to_string();
                    if let Some(p) = mail_imap::presets::for_email(&text) {
                        this.setup.use_preset(p, cx);
                    }
                }
                cx.notify();
            }),
            cx.subscribe(&setup_password, |this, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Submit) {
                    this.connect_imap(cx);
                }
            }),
        ];
        let market = Market::new(cx);
        let mut subs = subs;
        // Filter the marketplace as you type.
        subs.push(cx.subscribe(&market.search, |_, _, _: &InputEvent, cx| cx.notify()));
        // Settings search filters as you type, from the top of the results.
        let settings_state = SettingsState::new(cx);
        subs.push(cx.subscribe(&settings_state.search, |this, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Changed) {
                this.settings.scroll.scroll_to_top();
            }
            cx.notify();
        }));
        let accounts_seen = mail.read(cx).accounts.len();
        #[allow(unused_mut)]
        let mut this = Self {
            mail,
            search,
            setup,
            accounts_seen,
            settings_open: false,
            settings: settings_state,
            changelog_open: false,
            market,
            privacy: Privacy::default(),
            updater,
            reader_body: cx.new(ReaderBody::new),
            sidebar_w,
            list_w,
            resizing: None,
            sidebar_collapsed,
            sidebar_anim: (0, if sidebar_collapsed { ui::RAIL_W } else { sidebar_w }),
            tray,
            show_requests,
            _desktop_poll: None,
            _usage_ping: None,
            composer: None,
            account_menu: false,
            welcome_step: 0,
            list_scroll: ScrollHandle::new(),
            focus_handle,
            _subscriptions: subs,
        };
        #[cfg(feature = "demo")]
        if let Ok(tab) = std::env::var("FREYR_SETTINGS") {
            // FREYR_SETTINGS=1 or a tab name; FREYR_SETTINGS_SEARCH=<query> searches.
            this.settings_open = true;
            if let Some(tab) = settings::Tab::from_name(&tab) {
                this.settings.tab = tab;
            }
            if let Ok(q) = std::env::var("FREYR_SETTINGS_SEARCH") {
                this.settings.search.update(cx, |s, cx| s.set_text(q, cx));
            }
        }
        #[cfg(feature = "demo")]
        if std::env::var("FREYR_ACCOUNT_MENU").is_ok() {
            this.account_menu = true;
        }
        // FREYR_MESSAGE=<n> opens the nth sample; FREYR_SELECT=1 selects some text in it.
        #[cfg(feature = "demo")]
        if let Some(n) = std::env::var("FREYR_MESSAGE").ok().and_then(|v| v.parse::<usize>().ok()) {
            let id = format!("demo{n:02}");
            this.mail.update(cx, |m, cx| m.select(&id, cx));
            if std::env::var("FREYR_SELECT").is_ok() {
                let body = this.mail.read(cx).body(&id).and_then(|b| match b {
                    BodyState::Ready(b) => Some(b.clone()),
                    _ => None,
                });
                this.reader_body.update(cx, |v, cx| {
                    v.sync(body, cx);
                    v.select_for_demo(1, 4..40, cx);
                });
            }
        }
        #[cfg(feature = "demo")]
        if std::env::var("FREYR_CHANGELOG").is_ok() {
            this.open_changelog(cx);
        }
        #[cfg(feature = "demo")]
        if std::env::var("FREYR_PRIVACY").is_ok() {
            this.mail.update(cx, |m, cx| {
                m.update_settings(|s| { s.extensions.installed.insert(privacy_blur::ID.into()); }, cx)
            });
        }
        #[cfg(feature = "demo")]
        if let Ok(v) = std::env::var("FREYR_EXTENSIONS") {
            this.open_extensions(cx);
            if v == "privacy" {
                this.market.selected = Some(privacy_blur::ID.into());
            }
        }
        #[cfg(feature = "demo")]
        if std::env::var("FREYR_TEST_NOTIFY").is_ok() {
            this.test_notification(cx);
        }
        // Screenshot fixture: FREYR_SETUP=pick|google|microsoft|<preset id> opens setup.
        #[cfg(feature = "demo")]
        if let Ok(page) = std::env::var("FREYR_SETUP") {
            this.setup.open = true;
            match page.as_str() {
                "pick" => {}
                "google" => this.setup.page = SetupPage::Google,
                "microsoft" => this.setup.page = SetupPage::Microsoft,
                preset => {
                    if let Some(p) = mail_imap::presets::by_id(preset) {
                        this.setup.use_preset(p, cx);
                    }
                    this.setup.page = SetupPage::Imap;
                }
            }
        }
        this.install_desktop_hooks(window, cx);
        this
    }

    // ---------------------------------------------------- desktop integration

    pub fn has_tray(&self) -> bool {
        self.tray.is_some()
    }

    fn install_desktop_hooks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Close button: hide to the tray when enabled, otherwise quit as usual.
        let weak = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            let hide = weak
                .upgrade()
                .is_some_and(|ws| ws.read(cx).has_tray() && ws.read(cx).mail.read(cx).settings().close_to_tray);
            if hide {
                desktop::window::hide(window, cx);
            }
            !hide
        });
        // Tray clicks, "show yourself" requests from a second launch and a
        // pending update all arrive off the UI thread; poll them gently.
        self._desktop_poll = Some(cx.spawn_in(window, async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(150)).await;
            let alive = this.update_in(cx, |this, window, cx| this.poll_desktop(window, cx));
            if alive.is_err() {
                break;
            }
        }));
        // The anonymous hourly usage ping (release builds only, see stats.rs).
        if crate::stats::ENABLED_IN_BUILD {
            self._usage_ping = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(30)).await;
                let dir = dirs::config_dir().unwrap_or_else(std::env::temp_dir).join("Freyr");
                loop {
                    let Ok(on) = this.update(cx, |this, cx| this.mail.read(cx).settings().usage_ping) else { break };
                    if on && crate::stats::due(&dir) {
                        let dir = dir.clone();
                        cx.background_executor().spawn(async move { crate::stats::ping_if_due(dir) }).await;
                    }
                    cx.background_executor().timer(Duration::from_secs(5 * 60)).await;
                }
            }));
        }
        // Started by the login item: stay in the tray.
        if desktop::started_in_background() {
            cx.defer_in(window, |_, window, cx| desktop::window::hide(window, cx));
        }
    }

    fn poll_desktop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tray.is_some() {
            for command in Tray::poll() {
                self.on_tray(command, window, cx);
            }
        }
        if self.show_requests.as_ref().is_some_and(|rx| rx.try_iter().count() > 0) {
            desktop::window::show(window, cx);
        }
        if self.privacy.revealed && !desktop::window::is_visible(window) {
            self.conceal(cx);
        }
        // An installed update takes over silently while nobody is looking.
        let ready = matches!(self.updater.read(cx).state, UpdateState::Ready(_));
        if ready && self.composer.is_none() && !desktop::window::is_visible(window) {
            match update::relaunch(true) {
                Ok(()) => cx.quit(),
                Err(e) => log::warn!("relaunch after update: {e}"),
            }
        }
    }

    /// "Restart now": start the updated binary and hand over.
    pub fn restart_for_update(&mut self, cx: &mut Context<Self>) {
        match update::relaunch(false) {
            Ok(()) => cx.quit(),
            Err(e) => self.mail.update(cx, |m, cx| {
                m.set_status(crate::mail::StatusKind::Error, format!("Couldn't restart: {e}"));
                cx.notify();
            }),
        }
    }

    fn on_open_extensions(&mut self, _: &OpenExtensions, _: &mut Window, cx: &mut Context<Self>) {
        if self.market.open {
            self.close_extensions(cx);
        } else {
            self.open_extensions(cx);
        }
    }

    pub fn open_changelog(&mut self, cx: &mut Context<Self>) {
        self.account_menu = false;
        self.settings_open = false;
        self.market.open = false;
        self.changelog_open = true;
        self.updater.update(cx, |u, cx| {
            if u.releases.is_empty() || matches!(u.state, UpdateState::Failed(_)) {
                u.check(cx);
            }
        });
        cx.notify();
    }

    pub fn close_changelog(&mut self, cx: &mut Context<Self>) {
        self.changelog_open = false;
        cx.notify();
    }

    fn on_tray(&mut self, command: TrayCommand, window: &mut Window, cx: &mut Context<Self>) {
        match command {
            TrayCommand::Toggle => {
                if desktop::window::is_visible(window) && window.is_window_active() {
                    desktop::window::hide(window, cx);
                } else {
                    desktop::window::show(window, cx);
                }
            }
            TrayCommand::Open => desktop::window::show(window, cx),
            TrayCommand::Compose => {
                desktop::window::show(window, cx);
                self.on_compose(&Compose, window, cx);
            }
            TrayCommand::Refresh => self.mail.update(cx, |m, cx| m.refresh(cx)),
            TrayCommand::Settings => {
                desktop::window::show(window, cx);
                self.settings_open = true;
                cx.notify();
            }
            TrayCommand::Quit => cx.quit(),
        }
    }

    fn on_new_mail(
        &mut self,
        account: &str,
        items: &[desktop::notify::NewMail],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let s = self.mail.read(cx).settings();
        let (notify, preview, sound, choice) = (s.notifications, s.notification_preview, s.sound, s.sound_choice);
        // Privacy Blur also keeps senders and subjects out of notifications.
        let preview = preview && !self.extension_installed(privacy_blur::ID, cx);
        let focused = desktop::window::is_visible(window) && window.is_window_active();
        if notify && !focused {
            desktop::notify::new_mail(account, items, preview);
        }
        if sound {
            desktop::sound::play(choice);
        }
    }

    // --------------------------------------------------------------- settings

    pub fn on_open_settings(&mut self, _: &OpenSettings, window: &mut Window, cx: &mut Context<Self>) {
        self.account_menu = false;
        self.market.open = false;
        self.changelog_open = false;
        self.settings_open = !self.settings_open;
        if self.settings_open {
            // Ready to type a search straight away.
            window.focus(&self.settings.search.focus_handle(cx), cx);
        }
        cx.notify();
    }

    /// Shows one tab, leaving any search.
    pub fn open_settings_tab(&mut self, tab: settings::Tab, cx: &mut Context<Self>) {
        self.settings.tab = tab;
        self.settings.search.update(cx, |s, cx| s.set_text("", cx));
        self.settings.scroll.scroll_to_top();
        cx.notify();
    }

    pub fn close_settings(&mut self, cx: &mut Context<Self>) {
        self.settings_open = false;
        cx.notify();
    }

    /// Changes a setting, saves it and applies side effects (login item).
    pub fn set_setting(&mut self, f: impl FnOnce(&mut mail_store::Settings), cx: &mut Context<Self>) {
        let before = self.mail.read(cx).settings().open_at_login;
        self.mail.update(cx, |m, cx| m.update_settings(f, cx));
        let after = self.mail.read(cx).settings().open_at_login;
        let auto_update = self.mail.read(cx).settings().auto_update;
        self.updater.update(cx, |u, _| u.auto_install = auto_update);
        if before != after {
            if let Err(e) = desktop::autostart::set(after) {
                self.mail.update(cx, |m, cx| {
                    m.update_settings(|s| s.open_at_login = before, cx);
                    m.set_status(crate::mail::StatusKind::Error, format!("Open at login: {e}"));
                });
            }
        }
        cx.notify();
    }

    /// Settings → Test: a sample notification and the chosen sound.
    pub fn test_notification(&mut self, cx: &mut Context<Self>) {
        let s = self.mail.read(cx).settings();
        let (preview, sound, choice) = (s.notification_preview, s.sound, s.sound_choice);
        let sample = [desktop::notify::NewMail {
            from: "Freyr".into(),
            subject: "Notifications are working".into(),
        }];
        desktop::notify::new_mail("Test", &sample, preview);
        if sound {
            desktop::sound::play(choice);
        }
    }

    fn scroll_selection_into_view(&self, cx: &App) {
        let mail = self.mail.read(cx);
        if let Some(sel) = &mail.selected {
            if let Some(ix) = mail.visible().iter().position(|m| &m.id == sel) {
                self.list_scroll.scroll_to_item(ix);
            }
        }
    }

    pub fn open_composer(&mut self, init: ComposeInit, window: &mut Window, cx: &mut Context<Self>) {
        if self.composer.is_some() {
            return;
        }
        let Some(account) = self.mail.read(cx).active_account() else { return };
        if account.needs_reauth {
            self.mail.update(cx, |m, cx| {
                m.set_status(crate::mail::StatusKind::Error, "Sign in again before sending");
                cx.notify();
            });
            return;
        }
        let account_id = account.id().to_string();
        let mail = self.mail.clone();
        let composer = cx.new(|cx| Composer::new(mail, account_id, init, window, cx));
        let sub = cx.subscribe_in(&composer, window, |this, _, ev: &ComposerEvent, window, cx| {
            match ev {
                ComposerEvent::Closed => {
                    this.composer = None;
                    window.focus(&this.focus_handle, cx);
                    cx.notify();
                }
            }
        });
        self._subscriptions.push(sub);
        self.composer = Some(composer);
        cx.notify();
    }

    fn selected_with_body(&self, cx: &App) -> Option<(mail_core::MessageSummary, Option<String>, String)> {
        let mail = self.mail.read(cx);
        let m = mail.selected_message()?.clone();
        let body = match mail.body(&m.id) {
            Some(BodyState::Ready(b)) => Some(b.text.clone()),
            _ => None,
        };
        Some((m, body, mail.active_id().unwrap_or_default()))
    }

    // -------------------------------------------------------------- actions

    fn on_select_next(&mut self, _: &SelectNext, _: &mut Window, cx: &mut Context<Self>) {
        self.mail.update(cx, |m, cx| m.move_selection(1, cx));
    }

    fn on_select_prev(&mut self, _: &SelectPrev, _: &mut Window, cx: &mut Context<Self>) {
        self.mail.update(cx, |m, cx| m.move_selection(-1, cx));
    }

    fn on_star(&mut self, _: &ToggleStar, _: &mut Window, cx: &mut Context<Self>) {
        self.mail.update(cx, |m, cx| m.toggle_star(cx));
    }

    fn on_read(&mut self, _: &ToggleRead, _: &mut Window, cx: &mut Context<Self>) {
        self.mail.update(cx, |m, cx| m.toggle_read(cx));
    }

    fn on_archive(&mut self, _: &Archive, _: &mut Window, cx: &mut Context<Self>) {
        self.mail.update(cx, |m, cx| m.archive(cx));
    }

    fn on_trash(&mut self, _: &Trash, _: &mut Window, cx: &mut Context<Self>) {
        self.mail.update(cx, |m, cx| m.trash(cx));
    }

    fn on_spam(&mut self, _: &ReportSpam, _: &mut Window, cx: &mut Context<Self>) {
        self.mail.update(cx, |m, cx| m.report_spam(cx));
    }

    pub fn on_reply(&mut self, _: &Reply, window: &mut Window, cx: &mut Context<Self>) {
        self.reply(false, window, cx);
    }

    pub fn on_reply_all(&mut self, _: &ReplyAll, window: &mut Window, cx: &mut Context<Self>) {
        self.reply(true, window, cx);
    }

    fn reply(&mut self, all: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((m, body, me)) = self.selected_with_body(cx) else { return };
        let init = if m.is_draft() {
            ComposeInit::edit_draft(&m, body.as_deref())
        } else {
            ComposeInit::reply(&m, body.as_deref(), &me, all)
        };
        self.open_composer(init, window, cx);
    }

    pub fn on_forward(&mut self, _: &Forward, window: &mut Window, cx: &mut Context<Self>) {
        let Some((m, body, _)) = self.selected_with_body(cx) else { return };
        self.open_composer(ComposeInit::forward(&m, body.as_deref()), window, cx);
    }

    pub fn on_compose(&mut self, _: &Compose, window: &mut Window, cx: &mut Context<Self>) {
        self.open_composer(ComposeInit::default(), window, cx);
    }

    pub fn on_focus_search(&mut self, _: &FocusSearch, window: &mut Window, cx: &mut Context<Self>) {
        let target = if self.settings_open { &self.settings.search } else { &self.search };
        window.focus(&target.focus_handle(cx), cx);
    }

    fn on_cancel(&mut self, _: &Cancel, window: &mut Window, cx: &mut Context<Self>) {
        if self.market.open {
            return self.close_extensions(cx);
        }
        if self.changelog_open {
            return self.close_changelog(cx);
        }
        if self.settings_open {
            // First Escape clears the search, the next one closes.
            if !self.settings.query(cx).is_empty() {
                self.settings.search.update(cx, |s, cx| s.set_text("", cx));
                return;
            }
            return self.close_settings(cx);
        }
        self.account_menu = false;
        let had_text = !self.search.read(cx).text().is_empty();
        if had_text {
            self.search.update(cx, |s, cx| s.set_text("", cx));
        } else if matches!(self.mail.read(cx).mailbox, Mailbox::Search(_)) {
            self.mail.update(cx, |m, cx| m.set_mailbox(Mailbox::Inbox, cx));
        }
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub fn on_toggle_theme(&mut self, _: &ToggleTheme, _: &mut Window, cx: &mut Context<Self>) {
        self.mail.update(cx, |m, cx| m.toggle_theme(cx));
    }

    pub fn on_refresh(&mut self, _: &Refresh, _: &mut Window, cx: &mut Context<Self>) {
        self.mail.update(cx, |m, cx| m.refresh(cx));
    }

    pub fn on_add_account(&mut self, _: &AddAccount, _: &mut Window, cx: &mut Context<Self>) {
        self.account_menu = false;
        self.setup.reset(cx);
        self.setup.open = true;
        cx.notify();
    }

    /// "Skip for now": open the empty workspace; accounts can be added later.
    pub fn skip_setup(&mut self, cx: &mut Context<Self>) {
        self.setup.reset(cx);
        self.mail.update(cx, |m, cx| m.skip_setup(cx));
        cx.notify();
    }

    /// Opens a provider's setup page from the picker.
    pub fn choose_provider(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.setup.error = None;
        match id {
            // With a client available, go straight to the provider's sign-in
            // page; the card behind it shows "Waiting…" and a Cancel button.
            "google" => {
                self.setup.page = SetupPage::Google;
                if self.mail.read(cx).providers.google.is_some() {
                    self.mail.update(cx, |m, cx| m.begin_sign_in(ProviderKind::Gmail, None, cx));
                }
            }
            "microsoft" => {
                self.setup.page = SetupPage::Microsoft;
                if self.mail.read(cx).providers.microsoft.is_some() {
                    self.mail.update(cx, |m, cx| m.begin_sign_in(ProviderKind::Microsoft, None, cx));
                }
            }
            preset => {
                if let Some(p) = mail_imap::presets::by_id(preset) {
                    self.setup.use_preset(p, cx);
                }
                self.setup.page = SetupPage::Imap;
                let email = self.setup.email.clone();
                window.focus(&email.focus_handle(cx), cx);
            }
        }
        cx.notify();
    }

    /// "Sign in again": OAuth accounts go straight to the browser; password
    /// accounts reopen the form with their saved server settings.
    pub fn reauth(&mut self, email: String, provider: ProviderKind, cx: &mut Context<Self>) {
        if provider != ProviderKind::Imap {
            self.mail.update(cx, |m, cx| m.begin_sign_in(provider, Some(email), cx));
            return;
        }
        let server = self.mail.read(cx).accounts.iter().find(|a| a.id() == email).and_then(|a| a.account.server.clone());
        self.setup.reset(cx);
        self.setup.open = true;
        self.setup.page = SetupPage::Imap;
        if let Some(server) = server {
            let custom = mail_imap::presets::by_id(mail_imap::presets::CUSTOM_ID);
            if let Some(p) = mail_imap::presets::for_email(&email).or(custom) {
                self.setup.use_preset(p, cx);
            }
            let set = |e: &Entity<TextInput>, v: String, cx: &mut Context<Self>| e.update(cx, |i, cx| i.set_text(v, cx));
            set(&self.setup.imap_host.clone(), server.imap.host.clone(), cx);
            set(&self.setup.imap_port.clone(), server.imap.port.to_string(), cx);
            set(&self.setup.smtp_host.clone(), server.smtp.host.clone(), cx);
            set(&self.setup.smtp_port.clone(), server.smtp.port.to_string(), cx);
            if server.username != email {
                set(&self.setup.username.clone(), server.username.clone(), cx);
            }
            self.setup.imap_security = server.imap.security;
            self.setup.smtp_security = server.smtp.security;
        }
        let input = self.setup.email.clone();
        input.update(cx, |i, cx| i.set_text(email, cx));
        cx.notify();
    }

    pub fn connect_imap(&mut self, cx: &mut Context<Self>) {
        if self.setup.connecting {
            return;
        }
        if self.setup.needs_discovery(cx) {
            self.discover_servers(cx);
            return;
        }
        let (settings, email, password) = match self.setup.settings(cx) {
            Ok(v) => v,
            Err(e) => {
                self.setup.error = Some(e);
                cx.notify();
                return;
            }
        };
        self.setup.error = None;
        self.setup.connecting = true;
        let task = self.mail.update(cx, |m, cx| m.connect_imap(settings, email, password, cx));
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.setup.connecting = false;
                match result {
                    Ok(()) => this.setup.reset(cx),
                    Err(e) => this.setup.error = Some(e),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// "Other mail server": finds the servers from the address, then connects.
    /// Google- or Microsoft-hosted addresses go to their browser sign-in.
    fn discover_servers(&mut self, cx: &mut Context<Self>) {
        let email = self.setup.email.read(cx).text().trim().to_string();
        let error = if !mail_core::is_valid_address(&email) {
            Some("Enter your full email address")
        } else if self.setup.password.read(cx).text().is_empty() {
            Some("Enter your password")
        } else {
            None
        };
        if let Some(e) = error {
            self.setup.error = Some(e.into());
            cx.notify();
            return;
        }
        self.setup.error = None;
        self.setup.connecting = true;
        self.setup.discovering = true;
        cx.notify();
        let lookup = email.clone();
        let task = cx.background_executor().spawn(async move { mail_imap::discover(&lookup, DISCOVERY_TIMEOUT) });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            this.update(cx, |this, cx| {
                this.setup.connecting = false;
                this.setup.discovering = false;
                let browser = |kind: ProviderKind, this: &mut Self, cx: &mut Context<Self>| {
                    this.setup.page = if kind == ProviderKind::Gmail { SetupPage::Google } else { SetupPage::Microsoft };
                    let mail = this.mail.read(cx);
                    let ready = if kind == ProviderKind::Gmail { mail.providers.google.is_some() } else { mail.providers.microsoft.is_some() };
                    if ready {
                        let hint = Some(email.clone());
                        this.mail.update(cx, |m, cx| m.begin_sign_in(kind, hint, cx));
                    }
                };
                match found {
                    mail_imap::Discovered::Google => browser(ProviderKind::Gmail, this, cx),
                    mail_imap::Discovered::Microsoft => browser(ProviderKind::Microsoft, this, cx),
                    mail_imap::Discovered::Servers(servers) => {
                        this.setup.use_servers(&servers, &email, cx);
                        this.connect_imap(cx);
                    }
                    mail_imap::Discovered::NotFound => {
                        this.setup.advanced = true;
                        this.setup.error = Some(
                            "Couldn't find the server settings for this address. Enter them from your provider's help pages.".into(),
                        );
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn save_microsoft_client_id(&mut self, cx: &mut Context<Self>) {
        let id = self.setup.ms_client_id.read(cx).text().to_string();
        let result = self.mail.update(cx, |m, cx| {
            let dir = m.config_dir().ok_or_else(|| "This system has no configuration folder".to_string())?;
            let r = m.providers.save_microsoft_client_id(&dir, &id);
            if r.is_ok() {
                m.begin_sign_in(ProviderKind::Microsoft, None, cx);
            }
            cx.notify();
            r
        });
        self.setup.error = result.err();
        cx.notify();
    }

    fn on_next_account(&mut self, _: &NextAccount, _: &mut Window, cx: &mut Context<Self>) {
        self.mail.update(cx, |m, cx| {
            if !m.accounts.is_empty() {
                let next = (m.active + 1) % m.accounts.len();
                m.switch_account(next, cx);
            }
        });
    }

    pub fn on_open_in_gmail(&mut self, _: &OpenInGmail, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(url) = self.mail.read(cx).web_url() {
            cx.open_url(&url);
        }
    }

    fn on_goto_inbox(&mut self, _: &GotoInbox, _: &mut Window, cx: &mut Context<Self>) {
        self.mail.update(cx, |m, cx| m.set_mailbox(Mailbox::Inbox, cx));
    }

    /// Native file picker for the downloaded client_secret JSON.
    pub fn pick_client_file(&mut self, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            this.update(cx, |this, cx| {
                this.mail.update(cx, |m, cx| {
                    m.import_client_file(&path);
                    // Imported: continue straight to Google's sign-in page.
                    if m.providers.google.is_some() {
                        m.begin_sign_in(ProviderKind::Gmail, None, cx);
                    }
                    cx.notify();
                });
            })
            .ok();
        })
        .detach();
    }

    pub fn on_list_scrolled(&mut self, cx: &mut Context<Self>) {
        let offset = -self.list_scroll.offset().y;
        let max = self.list_scroll.max_offset().y;
        if max > px(0.) && offset >= max - px(300.) {
            self.mail.update(cx, |m, cx| m.load_more(cx));
        }
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Closing Settings with its search focused would leave keys going
        // nowhere: hand focus back so shortcuts keep working.
        if !self.settings_open && self.settings.search.read(cx).is_focused(window) {
            window.focus(&self.focus_handle, cx);
        }
        // A newly added account (from any sign-in path) closes the setup screen.
        let count = self.mail.read(cx).accounts.len();
        if count > self.accounts_seen && self.setup.open {
            self.setup.reset(cx);
        }
        self.accounts_seen = count;
        // Keep the selectable body view on the open message.
        let body = {
            let mail = self.mail.read(cx);
            mail.selected_message().and_then(|m| match mail.body(&m.id) {
                Some(BodyState::Ready(b)) => Some(b.clone()),
                _ => None,
            })
        };
        self.reader_body.update(cx, |view, cx| view.sync(body, cx));
        let mail = self.mail.read(cx);
        let ready = (!mail.accounts.is_empty() || mail.setup_skipped()) && !self.setup.open;

        let root = div()
            .id("workspace")
            .key_context("Mail")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::on_select_next))
            .on_action(cx.listener(Self::on_select_prev))
            .on_action(cx.listener(Self::on_star))
            .on_action(cx.listener(Self::on_read))
            .on_action(cx.listener(Self::on_archive))
            .on_action(cx.listener(Self::on_trash))
            .on_action(cx.listener(Self::on_spam))
            .on_action(cx.listener(Self::on_reply))
            .on_action(cx.listener(Self::on_reply_all))
            .on_action(cx.listener(Self::on_forward))
            .on_action(cx.listener(Self::on_compose))
            .on_action(cx.listener(Self::on_focus_search))
            .on_action(cx.listener(Self::on_cancel))
            .on_action(cx.listener(Self::on_toggle_theme))
            .on_action(cx.listener(Self::on_refresh))
            .on_action(cx.listener(Self::on_add_account))
            .on_action(cx.listener(Self::on_next_account))
            .on_action(cx.listener(Self::on_open_in_gmail))
            .on_action(cx.listener(Self::on_goto_inbox))
            .on_action(cx.listener(Self::on_open_settings))
            .on_action(cx.listener(Self::on_open_extensions))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| this.toggle_sidebar(cx)))
            .relative()
            .size_full()
            .flex()
            .font_family(ui::UI_FONT)
            .text_size(px(ui::UI_FONT_SIZE))
            .bg(rgb(theme::bg()))
            .text_color(rgb(theme::text()));

        if !ready {
            return root
                .child(welcome::render(self, mail, window, cx))
                .when(self.settings_open, |d| d.child(settings::render(self, mail, cx)))
                .when(self.changelog_open, |d| d.child(changelog::render(self, cx)))
                .when(self.market.open, |d| d.child(market::render(self, cx)))
                .into_any_element();
        }

        root.child(sidebar::render(self, mail, cx))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(titlebar::render(mail, self.list_w, self.privacy_covered(cx), window, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_h(px(0.))
                            .flex()
                            .relative()
                            .child(message_list::render(self, mail, window, cx))
                            .child(reader::render(mail, &self.reader_body, cx))
                            .when(self.privacy_covered(cx), |d| d.child(privacy_blur::render(self, cx))),
                    )
                    .child(status_bar::render(mail, self.composer.is_some(), cx)),
            )
            // Dividers: the sidebar's spans the full height; the list's starts below
            // the title bar, which is a window drag area.
            .when(!self.sidebar_collapsed, |d| d.child(self.resize_handle(Pane::Sidebar, self.sidebar_w, 0., cx)))
            .child(self.resize_handle(Pane::List, self.sidebar_width_now() + self.list_w, ui::TITLEBAR_H, cx))
            .when(self.resizing.is_some(), |d| d.cursor(CursorStyle::ResizeLeftRight))
            .on_mouse_move(cx.listener(Self::on_resize_move))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, cx| this.finish_resize(cx)))
            .children(self.composer.clone())
            .when(self.settings_open, |d| d.child(settings::render(self, mail, cx)))
            .when(self.changelog_open, |d| d.child(changelog::render(self, cx)))
            .when(self.market.open, |d| d.child(market::render(self, cx)))
            .into_any_element()
    }
}

/// A draggable divider between panes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    Sidebar,
    List,
}

impl Workspace {
    /// A 6px hit strip centred on the divider at `x`; shows an accent line on
    /// hover and while dragging. Double-click restores the default width.
    fn resize_handle(&self, pane: Pane, x: f32, top: f32, cx: &Context<Self>) -> impl IntoElement {
        let (id, group) = match pane {
            Pane::Sidebar => ("resize-sidebar", "resize-sidebar-group"),
            Pane::List => ("resize-list", "resize-list-group"),
        };
        let active = self.resizing == Some(pane);
        div()
            .id(id)
            .group(group)
            .absolute()
            .top(px(top))
            .bottom(px(ui::STATUSBAR_H))
            .left(px(x - 3.))
            .w(px(6.))
            .cursor(CursorStyle::ResizeLeftRight)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(2.))
                    .w(px(2.))
                    .when(active, |d| d.bg(rgb(theme::accent())))
                    .group_hover(group, |s| s.bg(rgb(theme::border_focused()))),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if e.click_count >= 2 {
                        match pane {
                            Pane::Sidebar => this.sidebar_w = ui::SIDEBAR_W,
                            Pane::List => this.list_w = ui::LIST_W,
                        }
                        this.resizing = Some(pane);
                        this.finish_resize(cx);
                    } else {
                        this.resizing = Some(pane);
                    }
                    cx.notify();
                }),
            )
    }

    fn on_resize_move(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pane) = self.resizing else { return };
        if e.pressed_button != Some(MouseButton::Left) {
            // The button was released outside the window.
            self.finish_resize(cx);
            return;
        }
        let x = f32::from(e.position.x);
        let win = f32::from(window.viewport_size().width);
        match pane {
            Pane::Sidebar => {
                self.sidebar_w = ui::pane_width(x, ui::SIDEBAR_RANGE, win - self.list_w - ui::READER_MIN);
            }
            Pane::List => {
                let side = self.sidebar_width_now();
                self.list_w = ui::pane_width(x - side, ui::LIST_RANGE, win - side - ui::READER_MIN);
            }
        }
        cx.notify();
    }

    /// The sidebar's width once any collapse/expand animation has finished.
    pub fn sidebar_width_now(&self) -> f32 {
        if self.sidebar_collapsed { ui::RAIL_W } else { self.sidebar_w }
    }

    /// Collapses the sidebar to icons, or expands it again (animated, remembered).
    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        let from = self.sidebar_width_now();
        self.sidebar_collapsed = !self.sidebar_collapsed;
        self.sidebar_anim = (self.sidebar_anim.0 + 1, from);
        self.account_menu = false;
        let open = !self.sidebar_collapsed;
        self.set_setting(|s| s.sidebar_open = Some(open), cx);
        cx.notify();
    }

    /// Ends a drag and remembers the widths.
    fn finish_resize(&mut self, cx: &mut Context<Self>) {
        if self.resizing.take().is_none() {
            return;
        }
        let (sidebar, list) = (self.sidebar_w, self.list_w);
        self.set_setting(
            |s| {
                s.sidebar_width = (sidebar != ui::SIDEBAR_W).then_some(sidebar);
                s.list_width = (list != ui::LIST_W).then_some(list);
            },
            cx,
        );
        cx.notify();
    }
}
