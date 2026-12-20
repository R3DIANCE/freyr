//! `MailBackend` over Microsoft Graph (`https://graph.microsoft.com/v1.0/me`).
//!
//! Graph is folder based; see `mail_core::backend` for how folders and flags map
//! onto labels. Every request asks for immutable ids
//! (`Prefer: IdType="ImmutableId"`) so a message keeps its id when it is moved
//! between folders, which the label model relies on.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fmt,
    sync::{
        atomic::{AtomicU8, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

use base64::{engine::general_purpose::STANDARD, Engine};
use mail_core::{
    is_valid_address, sanitize_display, Changes, DraftRef, Label, MailBackend, MailError, MailResult as Result,
    Mailbox, MessageBody, MessageSummary, OutgoingMessage, Page, Profile, ProviderKind,
};
use serde::Deserialize;
use serde_json::{json, Value};
use ureq::{http::Response, Body};

use crate::{
    graph::{self, Role, SyncState, API, BATCH_URL, PREFER_IMMUTABLE},
    http::{expect_ok, read_bytes, read_json, Http, MAX_RAW},
    oauth::{self, MsClient, Tokens},
};

/// Refresh the access token this long before it expires.
const EXPIRY_SLACK: Duration = Duration::from_secs(60);
/// Rounds of re-sending throttled sub-requests of one batch.
const BATCH_RETRIES: u32 = 3;
/// Delta pages: ids only, so large pages are cheap.
const PREFER_DELTA: &str = "IdType=\"ImmutableId\", odata.maxpagesize=500";
/// Upper bound on pages followed in one delta round (500 ids each).
const MAX_DELTA_PAGES: usize = 2_000;
const MAX_FOLDERS: usize = 500;

/// Called with a rotated refresh token, to persist it (e.g. in the keychain).
/// Runs while the token lock is held: it must not call back into the backend.
pub type OnRotate = Arc<dyn Fn(&str) + Send + Sync>;

pub struct MicrosoftBackend {
    http: Http,
    client: MsClient,
    email: String,
    /// The refresh token at construction; returned by `secret()`.
    initial_refresh_token: String,
    auth: Mutex<AuthState>,
    on_rotate: OnRotate,
    /// 0 = unknown, 1 = personal Microsoft account, 2 = work/school.
    consumer: AtomicU8,
    folders: Mutex<Option<Arc<Folders>>>,
}

struct AuthState {
    refresh_token: String,
    access: Option<AccessToken>,
}

struct AccessToken {
    bearer: String,
    expires_at: Instant,
}

impl From<&Tokens> for AccessToken {
    fn from(tokens: &Tokens) -> Self {
        Self {
            bearer: format!("Bearer {}", tokens.access_token),
            expires_at: Instant::now() + Duration::from_secs(tokens.expires_in),
        }
    }
}

/// Well-known folder ids and their roles.
#[derive(Default)]
struct Folders {
    roles: HashMap<String, Role>,
}

impl fmt::Debug for MicrosoftBackend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MicrosoftBackend")
            .field("email", &self.email)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct IdOnly {
    id: String,
}

#[derive(Deserialize)]
struct IdPage {
    #[serde(default)]
    value: Vec<IdOnly>,
    #[serde(rename = "@odata.nextLink")]
    next_link: Option<String>,
}

impl MicrosoftBackend {
    /// A backend for an account whose refresh token came from the keychain.
    /// No network I/O until the first call.
    pub fn new(client: MsClient, email: String, refresh_token: String, on_rotate: OnRotate) -> Self {
        let consumer = if graph::looks_consumer(&email) { 1 } else { 0 };
        Self {
            http: Http::new(),
            client,
            email,
            initial_refresh_token: refresh_token.clone(),
            auth: Mutex::new(AuthState {
                refresh_token,
                access: None,
            }),
            on_rotate,
            consumer: AtomicU8::new(consumer),
            folders: Mutex::new(None),
        }
    }

    /// Finishes sign-in: uses fresh tokens to discover which account was
    /// authorized and to build the initial sync token.
    pub fn connect(client: MsClient, tokens: Tokens, on_rotate: OnRotate) -> Result<(Self, Profile)> {
        let refresh_token = tokens.refresh_token.clone().filter(|t| !t.is_empty()).ok_or_else(|| {
            MailError::Auth("Microsoft did not return a refresh token (offline_access); try signing in again".into())
        })?;
        let mut backend = Self::new(client, String::new(), refresh_token, on_rotate);
        backend.note_tenant(&tokens);
        backend.auth.get_mut().unwrap_or_else(|p| p.into_inner()).access = Some(AccessToken::from(&tokens));
        let profile = backend.profile()?;
        backend.email = profile.email.clone();
        if backend.consumer.load(Ordering::Relaxed) == 0 && graph::looks_consumer(&backend.email) {
            backend.consumer.store(1, Ordering::Relaxed);
        }
        Ok((backend, profile))
    }

    /// The newest refresh token (after any rotation). `secret()` returns the one
    /// the backend was built with; rotations are reported through `on_rotate`.
    pub fn current_refresh_token(&self) -> String {
        self.auth.lock().unwrap_or_else(|p| p.into_inner()).refresh_token.clone()
    }

    fn note_tenant(&self, tokens: &Tokens) {
        if let Some(consumer) = tokens.is_consumer() {
            self.consumer.store(if consumer { 1 } else { 2 }, Ordering::Relaxed);
        }
    }

    // ---------------------------------------------------------------- auth

    fn bearer(&self, force_refresh: bool) -> Result<String> {
        let mut guard = self.auth.lock().unwrap_or_else(|p| p.into_inner());
        if !force_refresh {
            if let Some(token) = guard.access.as_ref() {
                if token.expires_at > Instant::now() + EXPIRY_SLACK {
                    return Ok(token.bearer.clone());
                }
            }
        }
        // Held across the refresh so parallel callers don't stampede the token endpoint.
        let tokens = oauth::refresh(&self.http, &self.client, &guard.refresh_token)?;
        self.note_tenant(&tokens);
        if let Some(rotated) = tokens.refresh_token.as_deref().filter(|t| !t.is_empty()) {
            if rotated != guard.refresh_token {
                guard.refresh_token = rotated.to_string();
                (self.on_rotate)(rotated);
            }
        }
        let token = AccessToken::from(&tokens);
        let bearer = token.bearer.clone();
        guard.access = Some(token);
        Ok(bearer)
    }

    /// Sends an authorized request, refreshing the token once on 401.
    fn authed(
        &self,
        build: impl Fn(&ureq::Agent, &str) -> std::result::Result<Response<Body>, ureq::Error>,
    ) -> Result<Response<Body>> {
        let bearer = self.bearer(false)?;
        let resp = self.http.with_retry(|agent| build(agent, &bearer))?;
        if resp.status().as_u16() != 401 {
            return Ok(resp);
        }
        let bearer = self.bearer(true)?;
        self.http.with_retry(|agent| build(agent, &bearer))
    }

    /// `url` is absolute and either built here or a validated server link.
    fn get_json<T: for<'de> Deserialize<'de>>(&self, url: &str, prefer: &str) -> Result<T> {
        read_json(self.authed(|agent, bearer| {
            agent
                .get(url)
                .header("Authorization", bearer)
                .header("Prefer", prefer)
                .header("Accept", "application/json")
                .call()
        })?)
    }

    fn post_json(&self, url: &str, body: &Value) -> Result<Value> {
        read_json(self.authed(|agent, bearer| {
            agent
                .post(url)
                .header("Authorization", bearer)
                .header("Prefer", PREFER_IMMUTABLE)
                .send_json(body)
        })?)
    }

    /// POSTs a base64 MIME message (`Content-Type: text/plain`), as Graph expects.
    fn post_mime(&self, url: &str, mime_b64: &str) -> Result<Response<Body>> {
        self.authed(|agent, bearer| {
            agent
                .post(url)
                .header("Authorization", bearer)
                .header("Prefer", PREFER_IMMUTABLE)
                .header("Content-Type", "text/plain")
                .send(mime_b64)
        })
    }

    fn message_url(&self, id: &str) -> Result<String> {
        Ok(format!("{API}/messages/{}", graph::id_segment(id)?))
    }

    // ------------------------------------------------------------- folders

    fn folders(&self) -> Result<Arc<Folders>> {
        let mut guard = self.folders.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(f) = guard.as_ref() {
            return Ok(f.clone());
        }
        let reqs: Vec<(String, String)> = graph::WELL_KNOWN
            .iter()
            .enumerate()
            .map(|(i, (name, _))| (i.to_string(), format!("/me/mailFolders/{name}?$select=id")))
            .collect();
        let mut items = self.batch(&reqs)?;
        let mut roles = HashMap::new();
        for (i, (name, role)) in graph::WELL_KNOWN.iter().enumerate() {
            match items.remove(&i.to_string()) {
                Some(item) if (200..300).contains(&item.status) => {
                    if let Some(id) = item.body.get("id").and_then(|v| v.as_str()) {
                        roles.insert(id.to_string(), *role);
                    }
                }
                // Archive, Clutter, … do not exist in every mailbox.
                Some(item) if item.status == 404 => log::debug!("no {name} folder"),
                Some(item) => return Err(crate::http::map_error(item.status, &item.body)),
                None => return Err(MailError::Parse("batch response is incomplete".into())),
            }
        }
        let folders = Arc::new(Folders { roles });
        *guard = Some(folders.clone());
        Ok(folders)
    }

    fn folder_pages(&self, first: String, out: &mut Vec<RawFolder>) -> Result<()> {
        #[derive(Deserialize)]
        struct Raw {
            #[serde(default)]
            value: Vec<RawFolder>,
            #[serde(rename = "@odata.nextLink")]
            next_link: Option<String>,
        }
        let mut url = first;
        loop {
            let raw: Raw = self.get_json(&url, PREFER_IMMUTABLE)?;
            out.extend(raw.value);
            match raw.next_link {
                Some(next) if out.len() < MAX_FOLDERS => url = graph::validate_graph_link(&next)?.to_string(),
                _ => return Ok(()),
            }
        }
    }

    // ------------------------------------------------------------- batches

    /// Runs up to 20 GETs in one `$batch`, re-sending throttled sub-requests.
    /// Returns the items by request id.
    fn batch(&self, reqs: &[(String, String)]) -> Result<HashMap<String, graph::BatchItem>> {
        debug_assert!(reqs.len() <= graph::BATCH_MAX);
        let mut done = HashMap::new();
        let mut pending: Vec<(String, String)> = reqs.to_vec();
        for round in 0..=BATCH_RETRIES {
            if pending.is_empty() {
                break;
            }
            let body = graph::batch_request(&pending);
            let items = graph::parse_batch(self.post_json(BATCH_URL, &body)?)?;
            let mut wait = Duration::ZERO;
            let mut retry = Vec::new();
            for (id, url) in pending {
                match items.get(&id) {
                    Some(item) if crate::http::is_retryable_status(item.status) && round < BATCH_RETRIES => {
                        wait = wait.max(item.retry_after().unwrap_or_else(|| crate::http::backoff(round + 1)));
                        retry.push((id, url));
                    }
                    _ => {}
                }
            }
            let retry_ids: HashSet<&String> = retry.iter().map(|(id, _)| id).collect();
            done.extend(items.into_iter().filter(|(id, _)| !retry_ids.contains(id)));
            pending = retry;
            if !pending.is_empty() {
                log::debug!("{} batched requests throttled, retrying in {wait:?}", pending.len());
                std::thread::sleep(wait);
            }
        }
        Ok(done)
    }

    // --------------------------------------------------------------- delta

    /// Follows a delta round to its `@odata.deltaLink`. With `collect` false
    /// (initial sync) ids are skipped. Returns (deltaLink, changed, removed).
    fn delta_round(&self, start: &str, collect: bool) -> Result<(String, Vec<String>, Vec<String>)> {
        #[derive(Deserialize)]
        struct Item {
            id: String,
            #[serde(rename = "@removed")]
            removed: Option<Value>,
        }
        #[derive(Deserialize)]
        struct Raw {
            #[serde(default)]
            value: Vec<Item>,
            #[serde(rename = "@odata.nextLink")]
            next_link: Option<String>,
            #[serde(rename = "@odata.deltaLink")]
            delta_link: Option<String>,
        }
        let mut changed = Vec::new();
        let mut removed = Vec::new();
        let mut url = start.to_string();
        for _ in 0..MAX_DELTA_PAGES {
            let raw: Raw = self.get_json(&url, PREFER_DELTA)?;
            if collect {
                for item in raw.value {
                    if graph::check_id(&item.id).is_err() {
                        continue;
                    }
                    if item.removed.is_some() {
                        removed.push(item.id);
                    } else {
                        changed.push(item.id);
                    }
                }
            }
            match (raw.next_link, raw.delta_link) {
                (Some(next), _) => url = graph::validate_graph_link(&next)?.to_string(),
                (None, Some(delta)) => return Ok((graph::validate_delta_link(&delta)?.to_string(), changed, removed)),
                (None, None) => return Err(MailError::Parse("delta page without a next or delta link".into())),
            }
        }
        Err(MailError::Parse("delta query did not finish".into()))
    }

    fn delta_start(folder: &str) -> String {
        graph::with_query(&format!("{API}/mailFolders/{folder}/messages/delta"), &[("$select", "id")])
    }

    /// Initial delta state for every tracked folder (ids skipped). Folders the
    /// mailbox lacks (often `archive`) are left out.
    fn initial_sync_state(&self, only: &[&str]) -> Result<BTreeMap<String, String>> {
        let mut links = BTreeMap::new();
        for folder in only {
            match self.delta_round(&Self::delta_start(folder), false) {
                Ok((link, _, _)) => {
                    links.insert(folder.to_string(), link);
                }
                Err(MailError::NotFound) => log::debug!("no {folder} folder to track"),
                Err(e) => return Err(e),
            }
        }
        Ok(links)
    }

    // --------------------------------------------------------------- drafts

    fn mime_b64(&self, msg: &OutgoingMessage, require_recipients: bool) -> Result<String> {
        for addr in msg.to.iter().chain(&msg.cc) {
            if !is_valid_address(addr) {
                return Err(MailError::Invalid(format!("invalid recipient: {addr}")));
            }
        }
        if require_recipients && msg.to.is_empty() && msg.cc.is_empty() {
            return Err(MailError::Invalid("no recipients".into()));
        }
        if self.email.is_empty() {
            return Err(MailError::Invalid("account address unknown".into()));
        }
        Ok(STANDARD.encode(mail_mime::build_raw(&self.email, msg)?))
    }

    fn create_draft(&self, msg: &OutgoingMessage) -> Result<String> {
        let mime = self.mime_b64(msg, false)?;
        let created: IdOnly = read_json(self.post_mime(&format!("{API}/messages"), &mime)?)?;
        graph::check_id(&created.id)?;
        Ok(created.id)
    }

    /// Deletes a draft (it goes to Deleted Items). Refuses non-drafts so a
    /// stale id can never remove a real message. Missing drafts are fine.
    fn remove_draft(&self, id: &str) -> Result<()> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Raw {
            #[serde(default)]
            is_draft: bool,
        }
        let url = self.message_url(id)?;
        let raw: Raw = match self.get_json(&graph::with_query(&url, &[("$select", "isDraft")]), PREFER_IMMUTABLE) {
            Err(MailError::NotFound) => return Ok(()),
            other => other?,
        };
        if !raw.is_draft {
            return Err(MailError::Invalid("not a draft".into()));
        }
        match expect_ok(self.authed(|agent, bearer| {
            agent
                .delete(&url)
                .header("Authorization", bearer)
                .header("Prefer", PREFER_IMMUTABLE)
                .call()
        })?) {
            Err(MailError::NotFound) => Ok(()),
            other => other,
        }
    }

    fn is_consumer(&self) -> bool {
        match self.consumer.load(Ordering::Relaxed) {
            1 => true,
            2 => false,
            _ => graph::looks_consumer(&self.email),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawFolder {
    id: String,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    child_folder_count: u32,
}

fn dup_error(e: &MailError) -> MailError {
    match e {
        MailError::Auth(m) => MailError::Auth(m.clone()),
        MailError::Network(m) => MailError::Network(m.clone()),
        MailError::Server { status, message } => MailError::Server {
            status: *status,
            message: message.clone(),
        },
        MailError::NotFound => MailError::NotFound,
        MailError::SyncExpired => MailError::SyncExpired,
        MailError::Parse(m) => MailError::Parse(m.clone()),
        MailError::Config(m) => MailError::Config(m.clone()),
        MailError::Cancelled => MailError::Cancelled,
        MailError::Invalid(m) => MailError::Invalid(m.clone()),
        MailError::Unsupported(m) => MailError::Unsupported(m),
    }
}

impl MailBackend for MicrosoftBackend {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Microsoft
    }

    fn email(&self) -> &str {
        &self.email
    }

    /// `GET /me`, plus the initial delta state of every tracked folder as the
    /// sync token (a full enumeration of their ids, which are discarded).
    fn profile(&self) -> Result<Profile> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Raw {
            display_name: Option<String>,
            mail: Option<String>,
            user_principal_name: Option<String>,
        }
        let url = graph::with_query(API,&[("$select", "displayName,mail,userPrincipalName")]);
        let raw: Raw = self.get_json(&url, PREFER_IMMUTABLE)?;
        let email = [raw.mail, raw.user_principal_name]
            .into_iter()
            .flatten()
            .map(|e| e.trim().to_string())
            .find(|e| is_valid_address(e))
            .ok_or_else(|| MailError::Parse("the account has no usable e-mail address".into()))?;
        let links = self.initial_sync_state(&graph::TRACKED)?;
        if links.is_empty() {
            return Err(MailError::Parse("no mail folders to track".into()));
        }
        Ok(Profile {
            email,
            display_name: raw
                .display_name
                .map(|n| sanitize_display(&n).trim().to_string())
                .filter(|n| !n.is_empty()),
            sync_token: SyncState::new(links).encode(),
        })
    }

    /// User folders: top-level children of the mailbox root that are not
    /// well-known, plus their subfolders as `Parent/Child`.
    fn labels(&self) -> Result<Vec<Label>> {
        let known = self.folders()?;
        let mut top = Vec::new();
        self.folder_pages(
            graph::with_query(
                &format!("{API}/mailFolders"),
                &[("$select", "id,displayName,childFolderCount"), ("$top", "250")],
            ),
            &mut top,
        )?;
        let mut out = Vec::new();
        let mut queue: Vec<(RawFolder, String)> = top
            .into_iter()
            .filter(|f| !known.roles.contains_key(&f.id))
            .map(|f| {
                let name = sanitize_display(&f.display_name).trim().to_string();
                (f, name)
            })
            .collect();
        while let Some((folder, name)) = queue.pop() {
            if graph::check_id(&folder.id).is_err() || out.len() >= MAX_FOLDERS {
                continue;
            }
            if folder.child_folder_count > 0 && name.matches('/').count() < 3 {
                let mut children = Vec::new();
                let url = graph::with_query(
                    &format!("{API}/mailFolders/{}/childFolders", graph::id_segment(&folder.id)?),
                    &[("$select", "id,displayName,childFolderCount"), ("$top", "250")],
                );
                self.folder_pages(url, &mut children)?;
                for child in children {
                    let child_name = format!("{name}/{}", sanitize_display(&child.display_name).trim());
                    queue.push((child, child_name));
                }
            }
            out.push(Label {
                id: folder.id,
                name,
                color: None,
            });
        }
        out.sort_by_key(|l| l.name.to_lowercase());
        Ok(out)
    }

    fn inbox_unread(&self) -> Result<u64> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Raw {
            #[serde(default)]
            unread_item_count: u64,
        }
        let url = graph::with_query(&format!("{API}/mailFolders/inbox"), &[("$select", "unreadItemCount")]);
        Ok(self.get_json::<Raw>(&url, PREFER_IMMUTABLE)?.unread_item_count)
    }

    fn list(&self, mailbox: &Mailbox, page: Option<&str>, page_size: u32) -> Result<Page> {
        let url = match page {
            // The link carries every query option of the first request.
            Some(link) => graph::validate_graph_link(link)?.to_string(),
            None => {
                let top = page_size.clamp(1, 1000).to_string();
                let folder = |name: &str| format!("{API}/mailFolders/{name}/messages");
                let newest = [("$select", "id"), ("$orderby", "receivedDateTime desc"), ("$top", top.as_str())];
                match mailbox {
                    Mailbox::Inbox => graph::with_query(&folder("inbox"), &newest),
                    Mailbox::Sent => graph::with_query(&folder("sentitems"), &newest),
                    Mailbox::Drafts => graph::with_query(&folder("drafts"), &newest),
                    Mailbox::Trash => graph::with_query(&folder("deleteditems"), &newest),
                    Mailbox::Spam => graph::with_query(&folder("junkemail"), &newest),
                    Mailbox::Label(id) => graph::with_query(&folder(&graph::id_segment(id)?), &newest),
                    Mailbox::AllMail => graph::with_query(&format!("{API}/messages"), &newest),
                    // With $orderby, the sorted property must come first in $filter.
                    Mailbox::Starred => graph::with_query(
                        &format!("{API}/messages"),
                        &[
                            ("$select", "id"),
                            (
                                "$filter",
                                "receivedDateTime ge 1900-01-01T00:00:00Z and flag/flagStatus eq 'flagged'",
                            ),
                            ("$orderby", "receivedDateTime desc"),
                            ("$top", top.as_str()),
                        ],
                    ),
                    // $search cannot be combined with $orderby; results come newest first.
                    Mailbox::Search(q) => {
                        if q.trim().is_empty() {
                            return Ok(Page::default());
                        }
                        graph::with_query(
                            &format!("{API}/messages"),
                            &[("$select", "id"), ("$search", &graph::search_value(q)), ("$top", top.as_str())],
                        )
                    }
                }
            }
        };
        let raw: IdPage = self.get_json(&url, PREFER_IMMUTABLE)?;
        let next_page = match raw.next_link {
            Some(link) => Some(graph::validate_graph_link(&link)?.to_string()),
            None => None,
        };
        Ok(Page {
            ids: raw
                .value
                .into_iter()
                .map(|m| m.id)
                .filter(|id| graph::check_id(id).is_ok())
                .collect(),
            next_page,
        })
    }

    fn metadata(&self, ids: &[String]) -> Vec<(String, Result<MessageSummary>)> {
        let folders = match self.folders() {
            Ok(f) => f,
            Err(e) => return ids.iter().map(|id| (id.clone(), Err(dup_error(&e)))).collect(),
        };
        let mut results: Vec<Option<Result<MessageSummary>>> = ids.iter().map(|_| None).collect();
        let mut valid: Vec<usize> = Vec::new();
        for (i, id) in ids.iter().enumerate() {
            match graph::id_segment(id) {
                Ok(_) => valid.push(i),
                Err(e) => results[i] = Some(Err(e)),
            }
        }
        let mut fatal: Option<MailError> = None;
        for chunk in valid.chunks(graph::BATCH_MAX) {
            if let Some(e) = &fatal {
                for &i in chunk {
                    results[i] = Some(Err(dup_error(e)));
                }
                continue;
            }
            let reqs: Vec<(String, String)> = chunk
                .iter()
                .map(|&i| {
                    let seg = graph::encode_component(&ids[i]);
                    (i.to_string(), format!("/me/messages/{seg}?$select={}", graph::MESSAGE_SELECT))
                })
                .collect();
            match self.batch(&reqs) {
                Ok(mut items) => {
                    for &i in chunk {
                        results[i] = Some(match items.remove(&i.to_string()) {
                            Some(item) => graph::batch_item_summary(item, &folders.roles),
                            None => Err(MailError::Parse("batch response is incomplete".into())),
                        });
                    }
                }
                Err(e) => {
                    for &i in chunk {
                        results[i] = Some(Err(dup_error(&e)));
                    }
                    if e.needs_reauth() {
                        fatal = Some(e);
                    }
                }
            }
        }
        ids.iter()
            .cloned()
            .zip(results)
            .map(|(id, r)| (id, r.unwrap_or(Err(MailError::Cancelled))))
            .collect()
    }

    fn body(&self, id: &str) -> Result<MessageBody> {
        let url = format!("{}/$value", self.message_url(id)?);
        let raw = read_bytes(
            self.authed(|agent, bearer| {
                agent
                    .get(&url)
                    .header("Authorization", bearer)
                    .header("Prefer", PREFER_IMMUTABLE)
                    .call()
            })?,
            MAX_RAW,
        )?;
        mail_mime::parse_body(&raw)
    }

    /// Delta query per tracked folder. Removals (deletes, and moves out of a
    /// folder) are reported as `changed`: `metadata` then yields `NotFound` for
    /// messages that are really gone, so `deleted` stays empty.
    fn changes(&self, sync_token: &str) -> Result<Changes> {
        let state = SyncState::decode(sync_token)?;
        let mut links = BTreeMap::new();
        let mut changed = Vec::new();
        for (folder, link) in state.links() {
            let (next, c, removed) = self.delta_round(link, true)?;
            links.insert(folder.clone(), next);
            changed.extend(c);
            changed.extend(removed);
        }
        // Folders created since the token was made (e.g. archive): start tracking.
        let missing: Vec<&str> = graph::TRACKED
            .iter()
            .copied()
            .filter(|f| !state.links().contains_key(*f))
            .collect();
        if !missing.is_empty() {
            links.extend(self.initial_sync_state(&missing)?);
        }
        let mut seen = HashSet::new();
        changed.retain(|id| seen.insert(id.clone()));
        Ok(Changes {
            sync_token: SyncState::new(links).encode(),
            changed,
            deleted: Vec::new(),
        })
    }

    /// UNREAD/STARRED become a PATCH; folder labels become one move
    /// (removing INBOX = archive, TRASH = Deleted Items, SPAM = Junk Email,
    /// removing TRASH/SPAM = back to Inbox, a user folder id = that folder).
    fn modify(&self, id: &str, add: &[&str], remove: &[&str]) -> Result<()> {
        let url = self.message_url(id)?;
        if let Some(body) = graph::patch_body(add, remove) {
            read_json::<Value>(self.authed(|agent, bearer| {
                agent
                    .patch(&url)
                    .header("Authorization", bearer)
                    .header("Prefer", PREFER_IMMUTABLE)
                    .send_json(&body)
            })?)?;
        }
        if let Some(dest) = graph::move_target(add, remove) {
            graph::check_id(&dest)?;
            self.post_json(&format!("{url}/move"), &json!({ "destinationId": dest }))?;
        }
        Ok(())
    }

    /// `POST /me/sendMail` with the base64 MIME message (saved to Sent Items).
    fn send(&self, msg: &OutgoingMessage) -> Result<()> {
        let mime = self.mime_b64(msg, true)?;
        expect_ok(self.post_mime(&format!("{API}/sendMail"), &mime)?)
    }

    /// Graph cannot replace a draft's MIME content, so an update creates a new
    /// draft and then deletes the old one. Draft id and message id are the same.
    fn save_draft(&self, draft: Option<&str>, source_message: Option<&str>, msg: &OutgoingMessage) -> Result<DraftRef> {
        let new_id = self.create_draft(msg)?;
        if let Some(old) = draft.or(source_message).filter(|old| *old != new_id) {
            if let Err(e) = self.remove_draft(old) {
                log::warn!("could not remove the previous draft: {e}");
            }
        }
        Ok(DraftRef {
            draft_id: new_id.clone(),
            message_id: new_id,
        })
    }

    /// Sends the final content as a new MIME message, then removes the draft.
    /// Once sent, a failed cleanup is only logged so the user is not prompted
    /// to send twice.
    fn send_draft(&self, draft_id: &str, msg: &OutgoingMessage) -> Result<()> {
        graph::check_id(draft_id)?;
        self.send(msg)?;
        if let Err(e) = self.remove_draft(draft_id) {
            log::warn!("message sent but the draft could not be removed: {e}");
        }
        Ok(())
    }

    fn delete_draft(&self, draft: Option<&str>, source_message: Option<&str>) -> Result<()> {
        match draft.or(source_message) {
            Some(id) => self.remove_draft(id),
            None => Ok(()),
        }
    }

    /// The Microsoft identity platform has no token revocation endpoint for
    /// personal accounts (work/school admins can revoke sessions in Entra), so
    /// removing an account just forgets the refresh token. Users can remove
    /// the app's access at https://account.live.com/consent/Manage.
    fn revoke(&self) -> Result<()> {
        Ok(())
    }

    /// The refresh token the backend was constructed with. Microsoft may rotate
    /// it on refresh; the new value is delivered to `on_rotate` (and is
    /// available from `current_refresh_token`).
    fn secret(&self) -> &str {
        &self.initial_refresh_token
    }

    /// Outlook on the web. Graph documents a per-message `webLink`, but not a
    /// URL format to build from an id, so this opens the mailbox.
    fn web_url(&self, _message: &MessageSummary) -> Option<String> {
        Some(if self.is_consumer() {
            "https://outlook.live.com/mail/0/".to_string()
        } else {
            "https://outlook.office.com/mail/".to_string()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn backend(email: &str) -> MicrosoftBackend {
        MicrosoftBackend::new(
            MsClient::new("0b5f2c3e-1a2b-4c3d-8e9f-0123456789ab").unwrap(),
            email.into(),
            "refresh-secret".into(),
            Arc::new(|_| {}),
        )
    }

    #[test]
    fn lazy_backend_basics() {
        let b = backend("ana@outlook.com");
        assert_eq!(b.kind(), ProviderKind::Microsoft);
        assert_eq!(MailBackend::email(&b), "ana@outlook.com");
        assert_eq!(b.secret(), "refresh-secret");
        assert_eq!(b.current_refresh_token(), "refresh-secret");
        assert!(b.revoke().is_ok());
        assert!(!format!("{b:?}").contains("refresh-secret"));
        let m = MessageSummary {
            id: "x".into(),
            thread_id: String::new(),
            from_name: String::new(),
            from_addr: String::new(),
            to: String::new(),
            cc: String::new(),
            subject: String::new(),
            snippet: String::new(),
            date_ms: 0,
            labels: Default::default(),
            message_id: None,
            references: vec![],
        };
        assert_eq!(b.web_url(&m).as_deref(), Some("https://outlook.live.com/mail/0/"));
        assert_eq!(backend("bo@contoso.com").web_url(&m).as_deref(), Some("https://outlook.office.com/mail/"));
    }

    #[test]
    fn rejects_bad_input_before_io() {
        let b = backend("ana@outlook.com");
        assert!(matches!(b.body("../me"), Err(MailError::Invalid(_))));
        assert!(matches!(b.modify("a b", &["UNREAD"], &[]), Err(MailError::Invalid(_))));
        assert!(matches!(
            b.list(&Mailbox::Inbox, Some("https://evil.example/v1.0/me/messages"), 10),
            Err(MailError::Invalid(_))
        ));
        assert!(matches!(b.changes("garbage"), Err(MailError::SyncExpired)));
        let msg = OutgoingMessage {
            to: vec!["not an address".into()],
            ..Default::default()
        };
        assert!(matches!(b.send(&msg), Err(MailError::Invalid(_))));
        assert!(matches!(b.send(&OutgoingMessage::default()), Err(MailError::Invalid(_))));
    }

    #[test]
    fn errors_duplicate() {
        assert!(matches!(dup_error(&MailError::Auth("x".into())), MailError::Auth(m) if m == "x"));
        assert!(matches!(dup_error(&MailError::NotFound), MailError::NotFound));
    }
}
