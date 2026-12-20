//! Application state: accounts, cached messages, sync and every mail action.
//! Providers are reached only through `dyn MailBackend`.
//!
//! All network I/O runs on GPUI's background executor; results are applied on
//! the main thread. Actions update the UI immediately and roll back on failure.

use std::{
    collections::{HashMap, VecDeque},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

use gpui::{Context, EventEmitter, SharedString, Task};
use mail_core::{
    labels, Account, DraftRef, Label, MailError, Mailbox, MessageBody, MessageSummary, OutgoingMessage, Profile,
    ProviderKind, ServerSettings,
};
use mail_gmail::OAuthClient;
use mail_store::{Secrets, Settings, Store, ThemePreference};

use crate::desktop::notify::NewMail;

use crate::{
    providers::{Backend, Providers},
    theme,
};

const PAGE_SIZE: u32 = 50;
const POLL_INTERVAL: Duration = Duration::from_secs(60);
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(300);
const BODY_CACHE: usize = 64;

#[derive(Clone, Debug, PartialEq)]
pub enum StatusKind {
    Ok,
    Busy,
    Error,
}

#[derive(Clone, Debug)]
pub struct Status {
    pub kind: StatusKind,
    pub text: SharedString,
}

#[derive(Default)]
pub struct ListState {
    pub ids: Vec<String>,
    pub next_page: Option<String>,
    pub loading: bool,
    pub loaded: bool,
}

pub enum BodyState {
    Loading,
    Ready(Arc<MessageBody>),
    Failed(String),
}

pub struct AccountState {
    pub account: Account,
    client: Option<Backend>,
    pub messages: HashMap<String, MessageSummary>,
    pub lists: HashMap<Mailbox, ListState>,
    pub labels: Vec<Label>,
    pub inbox_unread: u64,
    bodies: HashMap<String, BodyState>,
    body_order: VecDeque<String>,
    sync_token: Option<String>,
    pub needs_reauth: bool,
    syncing: bool,
}

impl AccountState {
    fn new(account: Account, client: Option<Backend>) -> Self {
        Self {
            needs_reauth: client.is_none(),
            account,
            client,
            messages: HashMap::new(),
            lists: HashMap::new(),
            labels: Vec::new(),
            inbox_unread: 0,
            bodies: HashMap::new(),
            body_order: VecDeque::new(),
            sync_token: None,
            syncing: false,
        }
    }

    pub fn id(&self) -> &str {
        self.account.id()
    }

    pub fn label_name(&self, id: &str) -> Option<&Label> {
        self.labels.iter().find(|l| l.id == id)
    }

    fn reset_cache(&mut self) {
        self.messages.clear();
        self.lists.clear();
        self.sync_token = None;
    }

    fn insert_body(&mut self, id: String, state: BodyState) {
        if !self.bodies.contains_key(&id) {
            self.body_order.push_back(id.clone());
            while self.body_order.len() > BODY_CACHE {
                if let Some(old) = self.body_order.pop_front() {
                    self.bodies.remove(&old);
                }
            }
        }
        self.bodies.insert(id, state);
    }
}

pub enum SignIn {
    Idle,
    Waiting(Arc<AtomicBool>),
}

pub struct Mail {
    store: Option<Store>,
    settings: Settings,
    pub providers: Providers,
    pub accounts: Vec<AccountState>,
    pub active: usize,
    pub mailbox: Mailbox,
    pub selected: Option<String>,
    /// Local filter typed into the search box (Enter runs a server search).
    pub filter: String,
    pub status: Status,
    pub sign_in: SignIn,
    _poll: Option<Task<()>>,
}

#[cfg(feature = "demo")]
#[path = "demo.rs"]
mod demo;

/// Events for the shell (notifications, sounds, tray).
pub enum MailEvent {
    /// Messages that just arrived in an account's inbox, unread.
    NewMail { account: String, items: Vec<NewMail> },
}

impl EventEmitter<MailEvent> for Mail {}

/// Only mail this recent counts as "new": an old message that merely changed
/// (and wasn't cached) must not raise a notification.
const NEW_MAIL_WINDOW_MS: i64 = 24 * 60 * 60 * 1000;

impl Mail {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let store = match Store::open() {
            Ok(s) => Some(s),
            Err(e) => {
                log::error!("cannot open config directory: {e}");
                None
            }
        };
        let settings = store.as_ref().map(Store::settings).unwrap_or_default();
        theme::set_dark(settings.theme == ThemePreference::Dark);

        let mut this = Self {
            store,
            settings,
            providers: Providers::default(),
            accounts: Vec::new(),
            active: 0,
            mailbox: Mailbox::Inbox,
            selected: None,
            filter: String::new(),
            status: Status {
                kind: StatusKind::Ok,
                text: "Ready".into(),
            },
            sign_in: SignIn::Idle,
            _poll: None,
        };
        this.load_providers();
        this.load_accounts();
        if let Some(active) = &this.settings.active_account {
            if let Some(ix) = this.accounts.iter().position(|a| a.id() == active) {
                this.active = ix;
            }
        }
        let ids: Vec<String> = this.accounts.iter().map(|a| a.id().to_string()).collect();
        for id in ids {
            this.bootstrap(&id, cx);
        }
        this._poll = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(POLL_INTERVAL).await;
            if this.update(cx, |this, cx| this.sync_all(cx)).is_err() {
                break;
            }
        }));
        this
    }

    // ---------------------------------------------------------------- setup

    pub fn config_dir(&self) -> Option<std::path::PathBuf> {
        self.store.as_ref().map(|s| s.dir().to_path_buf())
    }

    /// Re-reads OAuth app registrations (env vars and files in the config dir).
    pub fn load_providers(&mut self) {
        let dir = self.config_dir().unwrap_or_default();
        self.providers = Providers::discover(&dir);
    }

    /// Validates a downloaded Google client file and copies it into the config folder.
    pub fn import_client_file(&mut self, path: &std::path::Path) {
        let result = (|| -> Result<(), String> {
            let dir = self.config_dir().ok_or("This system has no configuration folder")?;
            let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
            if meta.len() > 64 * 1024 {
                return Err("That file is too large to be a Google client file".into());
            }
            let json = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            OAuthClient::from_google_json(&json).map_err(|e| e.to_string())?;
            let tmp = dir.join(".client_secret.json.tmp");
            std::fs::write(&tmp, &json).map_err(|e| e.to_string())?;
            std::fs::rename(&tmp, dir.join("client_secret.json")).map_err(|e| e.to_string())?;
            Ok(())
        })();
        match result {
            Ok(()) => {
                self.load_providers();
                if self.providers.google.is_some() {
                    self.set_status(StatusKind::Ok, "Google client imported");
                }
            }
            Err(e) => self.providers.google_error = Some(e),
        }
    }

    fn load_accounts(&mut self) {
        let Some(store) = &self.store else { return };
        for account in store.accounts() {
            let client = match Secrets::load(account.provider, account.id()) {
                Ok(Some(secret)) => self.providers.restore(&account, secret),
                Ok(None) => None,
                Err(e) => {
                    log::warn!("keychain: {e}");
                    None
                }
            };
            self.accounts.push(AccountState::new(account, client));
        }
    }

    fn save_accounts(&self) {
        if let Some(store) = &self.store {
            let accounts: Vec<Account> = self.accounts.iter().map(|a| a.account.clone()).collect();
            if let Err(e) = store.save_accounts(&accounts) {
                log::error!("saving accounts: {e}");
            }
        }
    }

    fn save_settings(&mut self) {
        self.settings.theme = if theme::is_dark() {
            ThemePreference::Dark
        } else {
            ThemePreference::Light
        };
        self.settings.active_account = self.active_account().map(|a| a.id().to_string());
        if let Some(store) = &self.store {
            if let Err(e) = store.save_settings(&self.settings) {
                log::error!("saving settings: {e}");
            }
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Changes and saves settings.
    pub fn update_settings(&mut self, f: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        f(&mut self.settings);
        self.save_settings();
        cx.notify();
    }

    /// Unread inbox messages across all accounts (for the tray badge).
    pub fn total_unread(&self) -> u64 {
        self.accounts.iter().map(|a| a.inbox_unread).sum()
    }

    pub fn setup_skipped(&self) -> bool {
        self.settings.setup_skipped
    }

    /// Remembers that first-run setup was skipped, so the app opens straight to
    /// the (empty) workspace next time.
    pub fn skip_setup(&mut self, cx: &mut Context<Self>) {
        self.settings.setup_skipped = true;
        self.save_settings();
        cx.notify();
    }

    pub fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        theme::set_dark(!theme::is_dark());
        self.save_settings();
        cx.notify();
    }

    // -------------------------------------------------------------- queries

    pub fn active_account(&self) -> Option<&AccountState> {
        self.accounts.get(self.active)
    }

    fn account_mut(&mut self, id: &str) -> Option<&mut AccountState> {
        self.accounts.iter_mut().find(|a| a.id() == id)
    }

    fn account(&self, id: &str) -> Option<&AccountState> {
        self.accounts.iter().find(|a| a.id() == id)
    }

    fn client(&self, id: &str) -> Option<Backend> {
        self.account(id).and_then(|a| a.client.clone())
    }

    pub fn active_id(&self) -> Option<String> {
        self.active_account().map(|a| a.id().to_string())
    }

    pub fn list_state(&self) -> Option<&ListState> {
        self.active_account()?.lists.get(&self.mailbox)
    }

    /// Messages of the current mailbox, newest first, after the local filter.
    pub fn visible(&self) -> Vec<&MessageSummary> {
        let Some(acc) = self.active_account() else { return Vec::new() };
        let mut items: Vec<&MessageSummary> = match &self.mailbox {
            Mailbox::Search(_) => acc
                .lists
                .get(&self.mailbox)
                .map(|l| l.ids.iter().filter_map(|id| acc.messages.get(id)).collect())
                .unwrap_or_default(),
            mailbox => acc
                .messages
                .values()
                .filter(|m| mailbox.contains(&m.labels))
                .collect(),
        };
        items.sort_by(|a, b| b.date_ms.cmp(&a.date_ms).then_with(|| a.id.cmp(&b.id)));
        let filter = self.filter.trim().to_lowercase();
        if !filter.is_empty() {
            items.retain(|m| {
                m.subject.to_lowercase().contains(&filter)
                    || m.from_name.to_lowercase().contains(&filter)
                    || m.from_addr.to_lowercase().contains(&filter)
                    || m.snippet.to_lowercase().contains(&filter)
            });
        }
        items
    }

    pub fn selected_message(&self) -> Option<&MessageSummary> {
        let id = self.selected.as_ref()?;
        self.active_account()?.messages.get(id)
    }

    /// The selected message in the provider's web client, if it has one.
    pub fn web_url(&self) -> Option<String> {
        let m = self.selected_message()?;
        self.active_account()?.client.as_ref()?.web_url(m)
    }

    pub fn body(&self, id: &str) -> Option<&BodyState> {
        self.active_account()?.bodies.get(id)
    }

    pub fn is_syncing(&self) -> bool {
        self.accounts.iter().any(|a| a.syncing || a.lists.values().any(|l| l.loading))
    }

    // ----------------------------------------------------------- navigation

    pub fn set_status(&mut self, kind: StatusKind, text: impl Into<SharedString>) {
        self.status = Status {
            kind,
            text: text.into(),
        };
    }

    pub fn switch_account(&mut self, ix: usize, cx: &mut Context<Self>) {
        if ix >= self.accounts.len() || ix == self.active {
            return;
        }
        self.active = ix;
        self.selected = None;
        if matches!(self.mailbox, Mailbox::Label(_) | Mailbox::Search(_)) {
            self.mailbox = Mailbox::Inbox;
        }
        self.save_settings();
        self.ensure_loaded(cx);
        self.select_first(cx);
        cx.notify();
    }

    pub fn set_mailbox(&mut self, mailbox: Mailbox, cx: &mut Context<Self>) {
        let force = matches!(mailbox, Mailbox::Search(_));
        if let (true, Some(id)) = (force, self.active_id()) {
            if let Some(acc) = self.account_mut(&id) {
                acc.lists.remove(&mailbox);
            }
        }
        self.mailbox = mailbox;
        self.selected = None;
        self.ensure_loaded(cx);
        self.select_first(cx);
        cx.notify();
    }

    fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.active_id() else { return };
        let loaded = self
            .account(&id)
            .and_then(|a| a.lists.get(&self.mailbox))
            .is_some_and(|l| l.loaded || l.loading);
        if !loaded {
            let mailbox = self.mailbox.clone();
            self.load_page(&id, mailbox, false, cx);
        }
    }

    pub fn select(&mut self, id: &str, cx: &mut Context<Self>) {
        self.selected = Some(id.to_string());
        let Some(acc_id) = self.active_id() else { return };
        self.load_body(&acc_id, id, cx);
        let unread = self.selected_message().is_some_and(|m| m.is_unread());
        if unread {
            self.modify(&acc_id, id, &[], &[labels::UNREAD], None, cx);
        }
        cx.notify();
    }

    pub fn select_first(&mut self, cx: &mut Context<Self>) {
        let first = self.visible().first().map(|m| m.id.clone());
        match first {
            Some(id) => self.select(&id, cx),
            None => self.selected = None,
        }
    }

    pub fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let ids: Vec<String> = self.visible().iter().map(|m| m.id.clone()).collect();
        if ids.is_empty() {
            return;
        }
        let current = self.selected.as_ref().and_then(|s| ids.iter().position(|id| id == s));
        let next = match current {
            Some(ix) => (ix as isize + delta).clamp(0, ids.len() as isize - 1) as usize,
            None => 0,
        };
        if Some(next) != current {
            self.select(&ids[next], cx);
        }
        // Near the end: fetch the next page.
        if next + 5 >= ids.len() {
            self.load_more(cx);
        }
    }

    /// After the selected message leaves the view, select its neighbour.
    fn reselect(&mut self, old: &[String], removed: &str, cx: &mut Context<Self>) {
        if self.selected.as_deref() != Some(removed) {
            return;
        }
        let ix = old.iter().position(|id| id == removed).unwrap_or(0);
        let now: Vec<String> = self.visible().iter().map(|m| m.id.clone()).collect();
        self.selected = None;
        if !now.is_empty() {
            let id = now[ix.min(now.len() - 1)].clone();
            self.select(&id, cx);
        }
    }

    // ---------------------------------------------------------------- sync

    /// Profile (history cursor), labels, unread count, then the current mailbox.
    fn bootstrap(&mut self, account_id: &str, cx: &mut Context<Self>) {
        let Some(client) = self.client(account_id) else { return };
        let id = account_id.to_string();
        if let Some(acc) = self.account_mut(&id) {
            acc.syncing = true;
        }
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let profile = client.profile()?;
                    let labels = client.labels()?;
                    let unread = client.inbox_unread().unwrap_or(0);
                    Ok::<_, MailError>((profile, labels, unread))
                })
                .await;
            this.update(cx, |this, cx| {
                if let Some(acc) = this.account_mut(&id) {
                    acc.syncing = false;
                }
                match result {
                    Ok((profile, labels, unread)) => {
                        if let Some(acc) = this.account_mut(&id) {
                            acc.sync_token = Some(profile.sync_token);
                            acc.labels = labels;
                            acc.inbox_unread = unread;
                            acc.needs_reauth = false;
                            if profile.display_name.is_some() && acc.account.display_name != profile.display_name {
                                acc.account.display_name = profile.display_name;
                                this.save_accounts();
                            }
                        }
                        let mailbox = if this.active_id().as_deref() == Some(id.as_str()) {
                            this.mailbox.clone()
                        } else {
                            Mailbox::Inbox
                        };
                        this.load_page(&id, mailbox, false, cx);
                    }
                    Err(e) => this.report(&id, "Sync failed", &e),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn load_more(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.active_id() else { return };
        let can = self
            .account(&id)
            .and_then(|a| a.lists.get(&self.mailbox))
            .is_some_and(|l| l.next_page.is_some() && !l.loading);
        if can {
            let mailbox = self.mailbox.clone();
            self.load_page(&id, mailbox, true, cx);
        }
    }

    fn load_page(&mut self, account_id: &str, mailbox: Mailbox, more: bool, cx: &mut Context<Self>) {
        let Some(client) = self.client(account_id) else { return };
        let id = account_id.to_string();
        let Some(acc) = self.account_mut(&id) else { return };
        let list = acc.lists.entry(mailbox.clone()).or_default();
        if list.loading {
            return;
        }
        let page_token = if more { list.next_page.clone() } else { None };
        if more && page_token.is_none() {
            return;
        }
        list.loading = true;
        let known: std::collections::HashSet<String> = acc.messages.keys().cloned().collect();
        let mb = mailbox.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let page = client.list(&mb, page_token.as_deref(), PAGE_SIZE)?;
                    let missing: Vec<String> =
                        page.ids.iter().filter(|id| !known.contains(*id)).cloned().collect();
                    let fetched = client.metadata(&missing);
                    Ok::<_, MailError>((page, fetched))
                })
                .await;
            this.update(cx, |this, cx| {
                let was_empty = this.visible().is_empty();
                let is_current = this.active_id().as_deref() == Some(id.as_str()) && this.mailbox == mailbox;
                let mut error = None;
                if let Some(acc) = this.account_mut(&id) {
                    let list = acc.lists.entry(mailbox.clone()).or_default();
                    list.loading = false;
                    match result {
                        Ok((page, fetched)) => {
                            list.loaded = true;
                            list.next_page = page.next_page;
                            if !more {
                                list.ids.clear();
                            }
                            list.ids.extend(page.ids);
                            for (_, r) in fetched {
                                match r {
                                    Ok(m) => {
                                        acc.messages.insert(m.id.clone(), m);
                                    }
                                    Err(e) if e.needs_reauth() => error = Some(e),
                                    Err(_) => {}
                                }
                            }
                        }
                        Err(e) => error = Some(e),
                    }
                }
                if let Some(e) = error {
                    this.report(&id, "Could not load messages", &e);
                } else if is_current && this.status.kind != StatusKind::Error {
                    this.set_status(StatusKind::Ok, "Up to date");
                }
                if is_current && was_empty && this.selected.is_none() {
                    this.select_first(cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.active_id() {
            let needs_bootstrap = self.account(&id).is_some_and(|a| a.sync_token.is_none());
            if needs_bootstrap {
                self.bootstrap(&id, cx);
            } else {
                self.sync(&id, cx);
            }
            self.set_status(StatusKind::Busy, "Syncing…");
        }
    }

    fn sync_all(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<String> = self.accounts.iter().map(|a| a.id().to_string()).collect();
        for id in ids {
            self.sync(&id, cx);
        }
    }

    /// Incremental sync through the history API.
    fn sync(&mut self, account_id: &str, cx: &mut Context<Self>) {
        let Some(client) = self.client(account_id) else { return };
        let id = account_id.to_string();
        let Some(acc) = self.account_mut(&id) else { return };
        if acc.syncing {
            return;
        }
        let Some(start) = acc.sync_token.clone() else { return };
        acc.syncing = true;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let delta = client.changes(&start)?;
                    let fetched = client.metadata(&delta.changed);
                    let unread = client.inbox_unread().ok();
                    Ok::<_, MailError>((delta, fetched, unread))
                })
                .await;
            this.update(cx, |this, cx| {
                let old: Vec<String> = this.visible().iter().map(|m| m.id.clone()).collect();
                let selected = this.selected.clone();
                if let Some(acc) = this.account_mut(&id) {
                    acc.syncing = false;
                }
                match result {
                    Ok((delta, fetched, unread)) => {
                        let mut new_unread = 0;
                        let mut arrived = Vec::new();
                        let cutoff = jiff::Timestamp::now().as_millisecond() - NEW_MAIL_WINDOW_MS;
                        if let Some(acc) = this.account_mut(&id) {
                            for gone in &delta.deleted {
                                acc.messages.remove(gone);
                            }
                            for (mid, r) in fetched {
                                match r {
                                    Ok(m) => {
                                        let is_new = !acc.messages.contains_key(&m.id);
                                        if is_new && m.is_unread() && m.labels.contains(labels::INBOX) {
                                            new_unread += 1;
                                            let from_me = m.from_addr.eq_ignore_ascii_case(&acc.account.email);
                                            if m.date_ms >= cutoff && !from_me {
                                                arrived.push(NewMail {
                                                    from: if m.from_name.is_empty() {
                                                        m.from_addr.clone()
                                                    } else {
                                                        m.from_name.clone()
                                                    },
                                                    subject: m.subject.clone(),
                                                });
                                            }
                                        }
                                        acc.messages.insert(m.id.clone(), m);
                                    }
                                    Err(MailError::NotFound) => {
                                        acc.messages.remove(&mid);
                                    }
                                    Err(_) => {}
                                }
                            }
                            acc.sync_token = Some(delta.sync_token);
                            if let Some(u) = unread {
                                acc.inbox_unread = u;
                            }
                        }
                        if let Some(sel) = selected {
                            this.reselect(&old, &sel, cx);
                        }
                        if !arrived.is_empty() {
                            cx.emit(MailEvent::NewMail { account: id.clone(), items: arrived });
                        }
                        this.set_status(
                            StatusKind::Ok,
                            if new_unread > 0 {
                                format!("{new_unread} new message{}", if new_unread == 1 { "" } else { "s" })
                            } else {
                                "Up to date".into()
                            },
                        );
                    }
                    Err(MailError::SyncExpired) => {
                        if let Some(acc) = this.account_mut(&id) {
                            acc.reset_cache();
                        }
                        this.bootstrap(&id, cx);
                    }
                    Err(e) => this.report(&id, "Sync failed", &e),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn load_body(&mut self, account_id: &str, message_id: &str, cx: &mut Context<Self>) {
        let Some(client) = self.client(account_id) else { return };
        let (aid, mid) = (account_id.to_string(), message_id.to_string());
        let Some(acc) = self.account_mut(&aid) else { return };
        if matches!(acc.bodies.get(&mid), Some(BodyState::Ready(_) | BodyState::Loading)) {
            return;
        }
        acc.insert_body(mid.clone(), BodyState::Loading);
        cx.spawn(async move |this, cx| {
            let m = mid.clone();
            let result = cx.background_executor().spawn(async move { client.body(&m) }).await;
            this.update(cx, |this, cx| {
                let state = match result {
                    Ok(body) => BodyState::Ready(Arc::new(body)),
                    Err(e) => {
                        if e.needs_reauth() {
                            this.report(&aid, "Could not open message", &e);
                        }
                        BodyState::Failed(e.to_string())
                    }
                };
                if let Some(acc) = this.account_mut(&aid) {
                    acc.insert_body(mid, state);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn report(&mut self, account_id: &str, what: &str, err: &MailError) {
        log::warn!("{what} ({account_id}): {err}");
        if err.needs_reauth() {
            if let Some(acc) = self.account_mut(account_id) {
                acc.needs_reauth = true;
            }
            self.set_status(StatusKind::Error, format!("Sign in again to {account_id}"));
        } else {
            self.set_status(StatusKind::Error, format!("{what}: {err}"));
        }
    }

    // ------------------------------------------------------------- actions

    /// Optimistic label change on one message, rolled back if the server refuses.
    fn modify(
        &mut self,
        account_id: &str,
        message_id: &str,
        add: &[&str],
        remove: &[&str],
        done: Option<&'static str>,
        cx: &mut Context<Self>,
    ) {
        let Some(client) = self.client(account_id) else {
            self.set_status(StatusKind::Error, format!("Sign in again to {account_id}"));
            return;
        };
        let old_visible: Vec<String> = self.visible().iter().map(|m| m.id.clone()).collect();
        let Some(acc) = self.account_mut(account_id) else { return };
        let Some(msg) = acc.messages.get_mut(message_id) else { return };
        let before = msg.labels.clone();
        let was_unread_inbox = msg.is_unread() && msg.labels.contains(labels::INBOX);
        for l in add {
            msg.labels.insert(l.to_string());
        }
        for l in remove {
            msg.labels.remove(*l);
        }
        let now_unread_inbox = msg.is_unread() && msg.labels.contains(labels::INBOX);
        match (was_unread_inbox, now_unread_inbox) {
            (true, false) => acc.inbox_unread = acc.inbox_unread.saturating_sub(1),
            (false, true) => acc.inbox_unread += 1,
            _ => {}
        }
        if let Some(done) = done {
            self.set_status(StatusKind::Ok, done);
        }
        self.reselect(&old_visible, message_id, cx);

        let (aid, mid) = (account_id.to_string(), message_id.to_string());
        let add: Vec<String> = add.iter().map(|s| s.to_string()).collect();
        let remove: Vec<String> = remove.iter().map(|s| s.to_string()).collect();
        cx.spawn(async move |this, cx| {
            let m = mid.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let add: Vec<&str> = add.iter().map(String::as_str).collect();
                    let remove: Vec<&str> = remove.iter().map(String::as_str).collect();
                    client.modify(&m, &add, &remove)
                })
                .await;
            if let Err(e) = result {
                this.update(cx, |this, cx| {
                    if let Some(msg) = this.account_mut(&aid).and_then(|a| a.messages.get_mut(&mid)) {
                        msg.labels = before;
                    }
                    this.report(&aid, "Action failed", &e);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
        cx.notify();
    }

    fn with_selected(&self) -> Option<(String, MessageSummary)> {
        Some((self.active_id()?, self.selected_message()?.clone()))
    }

    pub fn toggle_star(&mut self, cx: &mut Context<Self>) {
        let Some((aid, m)) = self.with_selected() else { return };
        if m.is_starred() {
            self.modify(&aid, &m.id, &[], &[labels::STARRED], Some("Unstarred"), cx);
        } else {
            self.modify(&aid, &m.id, &[labels::STARRED], &[], Some("Starred"), cx);
        }
    }

    pub fn toggle_read(&mut self, cx: &mut Context<Self>) {
        let Some((aid, m)) = self.with_selected() else { return };
        if m.is_unread() {
            self.modify(&aid, &m.id, &[], &[labels::UNREAD], Some("Marked as read"), cx);
        } else {
            self.modify(&aid, &m.id, &[labels::UNREAD], &[], Some("Marked as unread"), cx);
        }
    }

    /// Archive from the inbox, or move back to the inbox from elsewhere.
    pub fn archive(&mut self, cx: &mut Context<Self>) {
        let Some((aid, m)) = self.with_selected() else { return };
        if m.is_draft() || m.labels.contains(labels::TRASH) {
            return;
        }
        if m.labels.contains(labels::INBOX) {
            self.modify(&aid, &m.id, &[], &[labels::INBOX], Some("Archived"), cx);
        } else {
            let remove: &[&str] = if m.labels.contains(labels::SPAM) { &[labels::SPAM] } else { &[] };
            self.modify(&aid, &m.id, &[labels::INBOX], remove, Some("Moved to Inbox"), cx);
        }
    }

    pub fn report_spam(&mut self, cx: &mut Context<Self>) {
        let Some((aid, m)) = self.with_selected() else { return };
        if !m.labels.contains(labels::SPAM) {
            self.modify(&aid, &m.id, &[labels::SPAM], &[labels::INBOX], Some("Reported as spam"), cx);
        }
    }

    /// Move to Trash, or restore from it.
    pub fn trash(&mut self, cx: &mut Context<Self>) {
        let Some((aid, m)) = self.with_selected() else { return };
        if m.labels.contains(labels::TRASH) {
            self.modify(&aid, &m.id, &[], &[labels::TRASH], Some("Restored from Trash"), cx);
        } else {
            self.modify(&aid, &m.id, &[labels::TRASH], &[labels::INBOX], Some("Moved to Trash"), cx);
        }
    }

    // ------------------------------------------------------- send & drafts

    pub fn send(
        &mut self,
        account_id: &str,
        msg: OutgoingMessage,
        draft: Option<String>,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        let client = self.client(account_id);
        let aid = account_id.to_string();
        self.set_status(StatusKind::Busy, "Sending…");
        cx.notify();
        cx.spawn(async move |this, cx| {
            let Some(client) = client else {
                return Err(format!("Sign in again to {aid}"));
            };
            let result = cx
                .background_executor()
                .spawn(async move {
                    match draft {
                        Some(d) => client.send_draft(&d, &msg),
                        None => client.send(&msg),
                    }
                })
                .await;
            this.update(cx, |this, cx| {
                match &result {
                    Ok(_) => {
                        this.set_status(StatusKind::Ok, "Message sent");
                        this.sync(&aid, cx);
                    }
                    Err(e) => this.report(&aid, "Send failed", e),
                }
                cx.notify();
            })
            .ok();
            result.map(|_| ()).map_err(|e| e.to_string())
        })
    }

    /// Creates or updates a draft. `source_message` finds the draft of a
    /// message opened from the Drafts mailbox.
    pub fn save_draft(
        &mut self,
        account_id: &str,
        msg: OutgoingMessage,
        draft: Option<String>,
        source_message: Option<String>,
        cx: &mut Context<Self>,
    ) -> Task<Result<DraftRef, String>> {
        let client = self.client(account_id);
        let aid = account_id.to_string();
        cx.spawn(async move |this, cx| {
            let Some(client) = client else {
                return Err(format!("Sign in again to {aid}"));
            };
            let result = cx
                .background_executor()
                .spawn(async move {
                    client.save_draft(draft.as_deref(), source_message.as_deref(), &msg)
                })
                .await;
            this.update(cx, |this, cx| {
                match &result {
                    Ok(_) => {
                        this.set_status(StatusKind::Ok, "Draft saved");
                        this.sync(&aid, cx);
                    }
                    Err(e) => this.report(&aid, "Could not save draft", e),
                }
                cx.notify();
            })
            .ok();
            result.map_err(|e| e.to_string())
        })
    }

    pub fn discard_draft(
        &mut self,
        account_id: &str,
        draft: Option<String>,
        source_message: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if draft.is_none() && source_message.is_none() {
            return;
        }
        let Some(client) = self.client(account_id) else { return };
        let aid = account_id.to_string();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    client.delete_draft(draft.as_deref(), source_message.as_deref())
                })
                .await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        this.set_status(StatusKind::Ok, "Draft discarded");
                        this.sync(&aid, cx);
                    }
                    Err(e) => this.report(&aid, "Could not discard draft", &e),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // ------------------------------------------------------------ accounts

    /// Opens the provider's consent page and waits for the loopback redirect.
    pub fn begin_sign_in(&mut self, kind: ProviderKind, login_hint: Option<String>, cx: &mut Context<Self>) {
        if let SignIn::Waiting(cancel) = &self.sign_in {
            cancel.store(true, Ordering::Relaxed);
        }
        let pending = match self.providers.begin_oauth(kind, login_hint.as_deref()) {
            Ok(p) => p,
            Err(e) => {
                self.set_status(StatusKind::Error, format!("Sign-in failed: {e}"));
                return;
            }
        };
        cx.open_url(&pending.url);
        let cancel = Arc::new(AtomicBool::new(false));
        self.sign_in = SignIn::Waiting(cancel.clone());
        self.set_status(StatusKind::Busy, format!("Waiting for {} sign-in in your browser…", kind.title()));
        cx.spawn(async move |this, cx| {
            let flag = cancel.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let (backend, profile) = pending.wait(SIGN_IN_TIMEOUT, &flag)?;
                    Secrets::save(kind, &profile.email.to_lowercase(), backend.secret())
                        .map_err(|e| MailError::Config(e.to_string()))?;
                    Ok::<_, MailError>((backend, profile))
                })
                .await;
            this.update(cx, |this, cx| {
                if matches!(&this.sign_in, SignIn::Waiting(c) if Arc::ptr_eq(c, &cancel)) {
                    this.sign_in = SignIn::Idle;
                }
                match result {
                    Ok((backend, profile)) => this.add_account(backend, profile, None, cx),
                    Err(MailError::Cancelled) => this.set_status(StatusKind::Ok, "Sign-in cancelled"),
                    Err(e) => this.set_status(StatusKind::Error, format!("Sign-in failed: {e}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Connects a password-based (IMAP + SMTP) account. Resolves to an error
    /// message for the form, or Ok once the account is added.
    pub fn connect_imap(
        &mut self,
        settings: ServerSettings,
        email: String,
        password: String,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        self.set_status(StatusKind::Busy, format!("Connecting to {}…", settings.imap.host));
        cx.notify();
        cx.spawn(async move |this, cx| {
            let s = settings.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let (backend, profile) = crate::providers::connect_imap(s, email, password)?;
                    Secrets::save(ProviderKind::Imap, &profile.email.to_lowercase(), backend.secret())
                        .map_err(|e| MailError::Config(e.to_string()))?;
                    Ok::<_, MailError>((backend, profile))
                })
                .await;
            this.update(cx, |this, cx| {
                let out = match result {
                    Ok((backend, profile)) => {
                        this.add_account(backend, profile, Some(settings), cx);
                        Ok(())
                    }
                    Err(e) => {
                        this.set_status(StatusKind::Error, format!("Could not connect: {e}"));
                        Err(e.to_string())
                    }
                };
                cx.notify();
                out
            })
            .unwrap_or(Err("Window closed".into()))
        })
    }

    pub fn cancel_sign_in(&mut self, cx: &mut Context<Self>) {
        if let SignIn::Waiting(cancel) = &self.sign_in {
            cancel.store(true, Ordering::Relaxed);
        }
        self.sign_in = SignIn::Idle;
        cx.notify();
    }

    fn add_account(
        &mut self,
        client: Backend,
        profile: Profile,
        server: Option<ServerSettings>,
        cx: &mut Context<Self>,
    ) {
        let account = Account {
            email: profile.email.clone(),
            display_name: profile.display_name.clone(),
            provider: client.kind(),
            server: server.or_else(|| client.server_settings()),
        };
        let ix = match self.accounts.iter().position(|a| a.id() == account.id()) {
            Some(ix) => {
                let acc = &mut self.accounts[ix];
                acc.client = Some(client);
                acc.needs_reauth = false;
                acc.account = account;
                ix
            }
            None => {
                self.accounts.push(AccountState::new(account, Some(client)));
                self.accounts.len() - 1
            }
        };
        self.save_accounts();
        self.set_status(StatusKind::Ok, format!("Signed in as {}", profile.email));
        self.active = ix;
        self.mailbox = Mailbox::Inbox;
        self.selected = None;
        self.save_settings();
        let id = self.accounts[ix].id().to_string();
        self.bootstrap(&id, cx);
    }

    /// Forgets an account: revokes the grant, deletes the keychain entry and cache.
    pub fn remove_account(&mut self, ix: usize, cx: &mut Context<Self>) {
        if ix >= self.accounts.len() {
            return;
        }
        let acc = self.accounts.remove(ix);
        let id = acc.id().to_string();
        if let Err(e) = Secrets::delete(acc.account.provider, &id) {
            log::warn!("keychain: {e}");
        }
        if let Some(client) = acc.client {
            cx.background_executor()
                .spawn(async move {
                    if let Err(e) = client.revoke() {
                        log::warn!("revoking token: {e}");
                    }
                })
                .detach();
        }
        self.save_accounts();
        if self.active >= self.accounts.len() {
            self.active = self.accounts.len().saturating_sub(1);
        }
        self.selected = None;
        self.mailbox = Mailbox::Inbox;
        self.save_settings();
        self.set_status(StatusKind::Ok, format!("Removed {id}"));
        self.ensure_loaded(cx);
        self.select_first(cx);
        cx.notify();
    }
}
