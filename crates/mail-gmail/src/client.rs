//! Blocking Gmail REST client. Every method does network I/O and is meant to be
//! called from a background executor. The client is `Send + Sync`; share it in an `Arc`.

use std::{
    collections::{BTreeSet, HashSet},
    fmt,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};

use mail_core::{sanitize_display, Label, MessageBody, MessageSummary, OutgoingMessage};
use serde::Deserialize;
use serde_json::json;
use ureq::{http::Response, Body};

use crate::{
    error::{GmailError, Result},
    http::{expect_ok, read_json, Http},
    oauth::{self, OAuthClient, Tokens},
};

const API: &str = "https://gmail.googleapis.com/gmail/v1/users/me";
const METADATA_HEADERS: [&str; 7] = [
    "From",
    "To",
    "Cc",
    "Subject",
    "Message-ID",
    "References",
    "In-Reply-To",
];
const METADATA_WORKERS: usize = 8;
/// Refresh the access token this long before Google says it expires.
const EXPIRY_SLACK: Duration = Duration::from_secs(60);

pub struct GmailClient {
    http: Http,
    oauth: OAuthClient,
    email: String,
    refresh_token: String,
    access: Mutex<Option<AccessToken>>,
}

struct AccessToken {
    bearer: String,
    expires_at: Instant,
}

impl fmt::Debug for GmailClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GmailClient")
            .field("email", &self.email)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug)]
pub struct Profile {
    pub email: String,
    pub display_name: Option<String>,
    pub history_id: String,
}

#[derive(Clone, Debug, Default)]
pub struct MessagePage {
    pub ids: Vec<String>,
    pub next_page_token: Option<String>,
}

/// Changes since a history id. `changed` need their metadata (re)fetched.
#[derive(Clone, Debug, Default)]
pub struct HistoryDelta {
    pub history_id: String,
    pub changed: Vec<String>,
    pub deleted: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct DraftRef {
    pub draft_id: String,
    pub message_id: String,
    pub thread_id: String,
}

impl GmailClient {
    /// A client for an account whose refresh token came from the keychain.
    pub fn new(oauth: OAuthClient, email: String, refresh_token: String) -> Self {
        Self {
            http: Http::new(),
            oauth,
            email,
            refresh_token,
            access: Mutex::new(None),
        }
    }

    /// Finishes sign-in: uses fresh tokens to discover which account was authorized.
    pub fn connect(oauth: OAuthClient, tokens: Tokens) -> Result<(Self, Profile)> {
        let refresh_token = tokens.refresh_token.clone().ok_or_else(|| {
            GmailError::Auth("Google did not return a refresh token; try signing in again".into())
        })?;
        let client = Self {
            http: Http::new(),
            oauth,
            email: String::new(),
            refresh_token,
            access: Mutex::new(Some(AccessToken::from(&tokens))),
        };
        let profile = client.profile()?;
        Ok((
            Self {
                email: profile.email.clone(),
                ..client
            },
            profile,
        ))
    }

    pub fn email(&self) -> &str {
        &self.email
    }

    /// Needed once, to persist in the OS keychain. Never log it.
    pub fn refresh_token(&self) -> &str {
        &self.refresh_token
    }

    /// Revokes the grant at Google (best effort, used when removing an account).
    pub fn revoke(&self) -> Result<()> {
        oauth::revoke(&self.refresh_token)
    }

    // ---------------------------------------------------------------- auth

    fn bearer(&self, force_refresh: bool) -> Result<String> {
        let mut guard = self.access.lock().unwrap_or_else(|p| p.into_inner());
        if !force_refresh {
            if let Some(token) = guard.as_ref() {
                if token.expires_at > Instant::now() + EXPIRY_SLACK {
                    return Ok(token.bearer.clone());
                }
            }
        }
        // Held across the refresh so parallel workers don't stampede the token endpoint.
        let tokens = oauth::refresh(&self.http, &self.oauth, &self.refresh_token)?;
        let token = AccessToken::from(&tokens);
        let bearer = token.bearer.clone();
        *guard = Some(token);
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

    fn get_json<T: for<'de> Deserialize<'de>>(&self, path: &str, query: &[(&str, &str)]) -> Result<T> {
        let url = format!("{API}/{path}");
        read_json(self.authed(|agent, bearer| {
            let mut req = agent.get(&url).header("Authorization", bearer);
            for (k, v) in query {
                req = req.query(*k, *v);
            }
            req.call()
        })?)
    }

    fn post_json<T: for<'de> Deserialize<'de>>(&self, path: &str, body: &serde_json::Value) -> Result<T> {
        let url = format!("{API}/{path}");
        read_json(self.authed(|agent, bearer| {
            agent.post(&url).header("Authorization", bearer).send_json(body)
        })?)
    }

    fn post_empty(&self, path: &str) -> Result<()> {
        let url = format!("{API}/{path}");
        expect_ok(self.authed(|agent, bearer| {
            agent.post(&url).header("Authorization", bearer).send_empty()
        })?)
    }

    // ------------------------------------------------------------- reading

    pub fn profile(&self) -> Result<Profile> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Raw {
            email_address: String,
            history_id: String,
        }
        let raw: Raw = self.get_json("profile", &[])?;
        Ok(Profile {
            display_name: self.display_name(&raw.email_address),
            email: raw.email_address,
            history_id: raw.history_id,
        })
    }

    /// Best effort: the primary send-as identity's display name.
    fn display_name(&self, email: &str) -> Option<String> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct SendAs {
            send_as_email: String,
            display_name: Option<String>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Raw {
            #[serde(default)]
            send_as: Vec<SendAs>,
        }
        let raw: Raw = self.get_json("settings/sendAs", &[]).ok()?;
        raw.send_as
            .into_iter()
            .find(|s| s.send_as_email.eq_ignore_ascii_case(email))
            .and_then(|s| s.display_name)
            .map(|n| sanitize_display(&n))
            .filter(|n| !n.trim().is_empty())
    }

    /// User-created labels, sorted by name.
    pub fn labels(&self) -> Result<Vec<Label>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Color {
            background_color: Option<String>,
        }
        #[derive(Deserialize)]
        struct RawLabel {
            id: String,
            name: String,
            #[serde(rename = "type")]
            kind: Option<String>,
            color: Option<Color>,
        }
        #[derive(Deserialize)]
        struct Raw {
            #[serde(default)]
            labels: Vec<RawLabel>,
        }
        let raw: Raw = self.get_json("labels", &[])?;
        let mut labels: Vec<Label> = raw
            .labels
            .into_iter()
            .filter(|l| l.kind.as_deref() == Some("user"))
            .map(|l| Label {
                id: l.id,
                name: sanitize_display(&l.name),
                color: l.color.and_then(|c| c.background_color),
            })
            .collect();
        labels.sort_by_key(|l| l.name.to_lowercase());
        Ok(labels)
    }

    /// Unread message count of a label (system or user).
    pub fn unread_count(&self, label_id: &str) -> Result<u64> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Raw {
            #[serde(default)]
            messages_unread: u64,
        }
        let raw: Raw = self.get_json(&format!("labels/{}", check_id(label_id)?), &[])?;
        Ok(raw.messages_unread)
    }

    /// One page of message ids, newest first. `label` and `query` are optional filters.
    pub fn list_messages(
        &self,
        label: Option<&str>,
        query: Option<&str>,
        page_token: Option<&str>,
        max_results: u32,
    ) -> Result<MessagePage> {
        #[derive(Deserialize)]
        struct Id {
            id: String,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Raw {
            #[serde(default)]
            messages: Vec<Id>,
            next_page_token: Option<String>,
        }
        let max = max_results.clamp(1, 500).to_string();
        let mut q: Vec<(&str, &str)> = vec![("maxResults", &max)];
        if let Some(label) = label {
            q.push(("labelIds", label));
        }
        if let Some(query) = query.filter(|s| !s.trim().is_empty()) {
            q.push(("q", query));
        }
        if label == Some(mail_core::labels::SPAM) || label == Some(mail_core::labels::TRASH) {
            q.push(("includeSpamTrash", "true"));
        }
        if let Some(token) = page_token {
            q.push(("pageToken", token));
        }
        let raw: Raw = self.get_json("messages", &q)?;
        Ok(MessagePage {
            ids: raw
                .messages
                .into_iter()
                .map(|m| m.id)
                .filter(|id| check_id(id).is_ok())
                .collect(),
            next_page_token: raw.next_page_token,
        })
    }

    /// Headers, labels and snippet of one message.
    pub fn message_metadata(&self, id: &str) -> Result<MessageSummary> {
        let path = format!("messages/{}", check_id(id)?);
        let mut q: Vec<(&str, &str)> = vec![("format", "metadata")];
        q.extend(METADATA_HEADERS.iter().map(|h| ("metadataHeaders", *h)));
        let raw: RawMessage = self.get_json(&path, &q)?;
        Ok(raw.into_summary())
    }

    /// Fetches metadata for many messages with a small worker pool.
    /// Results keep the input order; each entry pairs the id with its outcome.
    pub fn messages_metadata(&self, ids: &[String]) -> Vec<(String, Result<MessageSummary>)> {
        let next = AtomicUsize::new(0);
        let results: Mutex<Vec<Option<Result<MessageSummary>>>> =
            Mutex::new((0..ids.len()).map(|_| None).collect());
        let workers = METADATA_WORKERS.min(ids.len());
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| loop {
                    let ix = next.fetch_add(1, Ordering::Relaxed);
                    let Some(id) = ids.get(ix) else { break };
                    let result = self.message_metadata(id);
                    let fatal = matches!(&result, Err(e) if e.needs_reauth());
                    results.lock().unwrap_or_else(|p| p.into_inner())[ix] = Some(result);
                    if fatal {
                        // No point hammering the API with a revoked grant.
                        next.store(usize::MAX / 2, Ordering::Relaxed);
                        break;
                    }
                });
            }
        });
        let results = results.into_inner().unwrap_or_else(|p| p.into_inner());
        ids.iter()
            .cloned()
            .zip(results)
            .map(|(id, r)| (id, r.unwrap_or(Err(GmailError::Cancelled))))
            .collect()
    }

    /// Downloads and parses the full message as plain text.
    pub fn message_body(&self, id: &str) -> Result<MessageBody> {
        #[derive(Deserialize)]
        struct Raw {
            raw: String,
        }
        let raw: Raw = self.get_json(&format!("messages/{}", check_id(id)?), &[("format", "raw")])?;
        Ok(mail_mime::parse_body(&mail_mime::decode_b64url(&raw.raw)?)?)
    }

    /// Changes since `start_history_id`. `HistoryExpired` means do a full resync.
    pub fn history(&self, start_history_id: &str) -> Result<HistoryDelta> {
        #[derive(Deserialize)]
        struct MsgRef {
            message: IdOnly,
        }
        #[derive(Deserialize)]
        struct IdOnly {
            id: String,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Entry {
            #[serde(default)]
            messages_added: Vec<MsgRef>,
            #[serde(default)]
            messages_deleted: Vec<MsgRef>,
            #[serde(default)]
            labels_added: Vec<MsgRef>,
            #[serde(default)]
            labels_removed: Vec<MsgRef>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Raw {
            #[serde(default)]
            history: Vec<Entry>,
            next_page_token: Option<String>,
            history_id: String,
        }

        if !start_history_id.bytes().all(|b| b.is_ascii_digit()) {
            return Err(GmailError::Invalid("bad history id".into()));
        }
        let mut changed: Vec<String> = Vec::new();
        let mut deleted: Vec<String> = Vec::new();
        let mut page_token: Option<String> = None;
        let history_id = loop {
            let mut q: Vec<(&str, &str)> = vec![
                ("startHistoryId", start_history_id),
                ("maxResults", "500"),
                ("historyTypes", "messageAdded"),
                ("historyTypes", "messageDeleted"),
                ("historyTypes", "labelAdded"),
                ("historyTypes", "labelRemoved"),
            ];
            if let Some(token) = page_token.as_deref() {
                q.push(("pageToken", token));
            }
            let raw: Raw = match self.get_json("history", &q) {
                Err(GmailError::NotFound) => return Err(GmailError::HistoryExpired),
                other => other?,
            };
            for entry in raw.history {
                for m in entry
                    .messages_added
                    .into_iter()
                    .chain(entry.labels_added)
                    .chain(entry.labels_removed)
                {
                    changed.push(m.message.id);
                }
                deleted.extend(entry.messages_deleted.into_iter().map(|m| m.message.id));
            }
            match raw.next_page_token {
                Some(token) => page_token = Some(token),
                None => break raw.history_id,
            }
        };
        let gone: HashSet<&String> = deleted.iter().collect();
        let mut seen = HashSet::new();
        let changed = changed
            .iter()
            .filter(|id| !gone.contains(id) && check_id(id).is_ok() && seen.insert((*id).clone()))
            .cloned()
            .collect();
        deleted.sort();
        deleted.dedup();
        Ok(HistoryDelta {
            history_id,
            changed,
            deleted,
        })
    }

    // ------------------------------------------------------------- writing

    pub fn modify_labels(&self, id: &str, add: &[&str], remove: &[&str]) -> Result<()> {
        let path = format!("messages/{}/modify", check_id(id)?);
        let _: serde_json::Value =
            self.post_json(&path, &json!({ "addLabelIds": add, "removeLabelIds": remove }))?;
        Ok(())
    }

    /// Moves to Trash (recoverable for 30 days). Permanent deletion is outside our scope.
    pub fn trash(&self, id: &str) -> Result<()> {
        self.post_empty(&format!("messages/{}/trash", check_id(id)?))
    }

    pub fn untrash(&self, id: &str) -> Result<()> {
        self.post_empty(&format!("messages/{}/untrash", check_id(id)?))
    }

    pub fn send(&self, msg: &OutgoingMessage) -> Result<String> {
        let body = self.message_json(msg)?;
        let sent: IdThread = self.post_json("messages/send", &body)?;
        Ok(sent.id)
    }

    // -------------------------------------------------------------- drafts

    pub fn create_draft(&self, msg: &OutgoingMessage) -> Result<DraftRef> {
        let body = json!({ "message": self.message_json(msg)? });
        let raw: RawDraft = self.post_json("drafts", &body)?;
        Ok(raw.into())
    }

    pub fn update_draft(&self, draft_id: &str, msg: &OutgoingMessage) -> Result<DraftRef> {
        let url = format!("{API}/drafts/{}", check_id(draft_id)?);
        let body = json!({ "id": draft_id, "message": self.message_json(msg)? });
        let raw: RawDraft = read_json(self.authed(|agent, bearer| {
            agent.put(&url).header("Authorization", bearer).send_json(&body)
        })?)?;
        Ok(raw.into())
    }

    pub fn delete_draft(&self, draft_id: &str) -> Result<()> {
        let url = format!("{API}/drafts/{}", check_id(draft_id)?);
        expect_ok(self.authed(|agent, bearer| {
            agent.delete(&url).header("Authorization", bearer).call()
        })?)
    }

    /// Sends a saved draft, with `msg` as its final content.
    pub fn send_draft(&self, draft_id: &str, msg: &OutgoingMessage) -> Result<String> {
        self.update_draft(draft_id, msg)?;
        let sent: IdThread = self.post_json("drafts/send", &json!({ "id": draft_id }))?;
        Ok(sent.id)
    }

    /// Finds the draft that owns a message shown in the Drafts mailbox.
    pub fn draft_for_message(&self, message_id: &str) -> Result<Option<DraftRef>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Raw {
            #[serde(default)]
            drafts: Vec<RawDraft>,
            next_page_token: Option<String>,
        }
        let mut page_token: Option<String> = None;
        for _ in 0..10 {
            let mut q: Vec<(&str, &str)> = vec![("maxResults", "100")];
            if let Some(token) = page_token.as_deref() {
                q.push(("pageToken", token));
            }
            let raw: Raw = self.get_json("drafts", &q)?;
            if let Some(d) = raw.drafts.into_iter().find(|d| d.message.id == message_id) {
                return Ok(Some(d.into()));
            }
            match raw.next_page_token {
                Some(token) => page_token = Some(token),
                None => break,
            }
        }
        Ok(None)
    }

    fn message_json(&self, msg: &OutgoingMessage) -> Result<serde_json::Value> {
        for addr in msg.to.iter().chain(&msg.cc) {
            if !mail_core::is_valid_address(addr) {
                return Err(GmailError::Invalid(format!("invalid recipient: {addr}")));
            }
        }
        let raw = mail_mime::encode_b64url(&mail_mime::build_raw(&self.email, msg)?);
        let mut body = json!({ "raw": raw });
        if let Some(thread) = msg.thread_id.as_deref() {
            body["threadId"] = json!(check_id(thread)?);
        }
        Ok(body)
    }
}

impl From<&Tokens> for AccessToken {
    fn from(tokens: &Tokens) -> Self {
        Self {
            bearer: format!("Bearer {}", tokens.access_token),
            expires_at: Instant::now() + Duration::from_secs(tokens.expires_in),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IdThread {
    id: String,
    #[serde(default)]
    thread_id: String,
}

#[derive(Deserialize)]
struct RawDraft {
    id: String,
    message: IdThread,
}

impl From<RawDraft> for DraftRef {
    fn from(d: RawDraft) -> Self {
        Self {
            draft_id: d.id,
            message_id: d.message.id,
            thread_id: d.message.thread_id,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawMessage {
    id: String,
    #[serde(default)]
    thread_id: String,
    #[serde(default)]
    label_ids: Vec<String>,
    #[serde(default)]
    snippet: String,
    #[serde(default)]
    internal_date: String,
    payload: Option<RawPayload>,
}

#[derive(Deserialize)]
struct RawPayload {
    #[serde(default)]
    headers: Vec<RawHeader>,
}

#[derive(Deserialize)]
struct RawHeader {
    name: String,
    value: String,
}

impl RawMessage {
    fn into_summary(self) -> MessageSummary {
        let pairs: Vec<(String, String)> = self
            .payload
            .map(|p| p.headers.into_iter().map(|h| (h.name, h.value)).collect())
            .unwrap_or_default();
        let h = mail_mime::parse_headers(&pairs);
        let in_reply_to = pairs
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case("In-Reply-To"))
            .map(|(_, v)| v.trim().to_string());
        let mut references = h.references;
        if references.is_empty() {
            references.extend(in_reply_to);
        }
        MessageSummary {
            id: self.id,
            thread_id: self.thread_id,
            from_name: h.from_name,
            from_addr: h.from_addr,
            to: h.to,
            cc: h.cc,
            subject: h.subject,
            snippet: sanitize_display(&unescape_html(&self.snippet)),
            date_ms: self.internal_date.parse().unwrap_or(0),
            labels: self.label_ids.into_iter().collect::<BTreeSet<_>>(),
            message_id: h.message_id,
            references,
        }
    }
}

/// Gmail ids are short alphanumeric tokens; anything else never reaches a URL.
fn check_id(id: &str) -> Result<&str> {
    let ok = !id.is_empty()
        && id.len() <= 128
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if ok {
        Ok(id)
    } else {
        Err(GmailError::Invalid(format!("bad id {id:?}")))
    }
}

/// Snippets arrive HTML-escaped.
fn unescape_html(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        rest = &rest[pos..];
        let end = rest.find(';').filter(|e| *e <= 10);
        let decoded = end.and_then(|e| {
            let entity = &rest[1..e];
            let ch = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ => entity
                    .strip_prefix("#x")
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .or_else(|| entity.strip_prefix('#').and_then(|d| d.parse().ok()))
                    .and_then(char::from_u32),
            };
            ch.map(|c| (c, e))
        });
        match decoded {
            Some((c, e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_validated() {
        assert!(check_id("18c2f0a9b3e4d5f6").is_ok());
        assert!(check_id("r-123_abc").is_ok());
        assert!(check_id("../profile").is_err());
        assert!(check_id("a?b=c").is_err());
        assert!(check_id("").is_err());
    }

    #[test]
    fn unescapes_snippets() {
        assert_eq!(unescape_html("it&#39;s &amp; &lt;b&gt;"), "it's & <b>");
        assert_eq!(unescape_html("AT&T &unknown; &#x41;"), "AT&T &unknown; A");
    }

    #[test]
    fn summary_from_metadata_json() {
        let raw: RawMessage = serde_json::from_str(
            r#"{"id":"abc","threadId":"t1","labelIds":["INBOX","UNREAD"],"snippet":"Hi &amp; bye",
                "internalDate":"1700000000000","payload":{"headers":[
                {"name":"From","value":"Ana <ana@example.com>"},
                {"name":"Subject","value":"Hello"},
                {"name":"Message-ID","value":"<m1@example.com>"}]}}"#,
        )
        .unwrap();
        let s = raw.into_summary();
        assert_eq!(s.from_name, "Ana");
        assert_eq!(s.subject, "Hello");
        assert_eq!(s.snippet, "Hi & bye");
        assert_eq!(s.date_ms, 1_700_000_000_000);
        assert!(s.is_unread());
        assert_eq!(s.message_id.as_deref(), Some("m1@example.com"));
    }
}
