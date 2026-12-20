//! Pure Microsoft Graph helpers: URL building and validation, id checks, the
//! sync-token encoding, message JSON → `MessageSummary` mapping and `$batch`
//! parsing. Nothing in here performs I/O, so it is unit tested offline.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use mail_core::{labels, sanitize_display, MailError, MailResult as Result, MessageSummary};
use serde::{Deserialize, Serialize};

pub(crate) const GRAPH_ORIGIN: &str = "https://graph.microsoft.com/";
pub(crate) const API: &str = "https://graph.microsoft.com/v1.0/me";
pub(crate) const BATCH_URL: &str = "https://graph.microsoft.com/v1.0/$batch";
/// Graph's limit on requests in one JSON batch.
pub(crate) const BATCH_MAX: usize = 20;
/// Stable ids across folder moves (the label model relies on it).
pub(crate) const PREFER_IMMUTABLE: &str = "IdType=\"ImmutableId\"";
pub(crate) const MESSAGE_SELECT: &str = "id,conversationId,subject,bodyPreview,from,toRecipients,\
ccRecipients,receivedDateTime,isRead,flag,parentFolderId,internetMessageId,isDraft";

/// What a well-known folder means in the label model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Role {
    Inbox,
    Sent,
    Drafts,
    Trash,
    Spam,
    /// Messages here have no system label: archived = "not in Inbox".
    Archive,
    /// Outbox, Conversation History, …: not a user folder, no label.
    Other,
}

impl Role {
    pub(crate) fn label(self) -> Option<&'static str> {
        match self {
            Role::Inbox => Some(labels::INBOX),
            Role::Sent => Some(labels::SENT),
            Role::Drafts => Some(labels::DRAFT),
            Role::Trash => Some(labels::TRASH),
            Role::Spam => Some(labels::SPAM),
            Role::Archive | Role::Other => None,
        }
    }
}

/// Well-known folder names resolved to ids, with their role.
pub(crate) const WELL_KNOWN: [(&str, Role); 10] = [
    ("inbox", Role::Inbox),
    ("sentitems", Role::Sent),
    ("drafts", Role::Drafts),
    ("deleteditems", Role::Trash),
    ("junkemail", Role::Spam),
    ("archive", Role::Archive),
    ("outbox", Role::Other),
    ("conversationhistory", Role::Other),
    ("scheduled", Role::Other),
    ("clutter", Role::Other),
];

/// Folders whose changes are tracked by delta queries.
pub(crate) const TRACKED: [&str; 6] = ["inbox", "drafts", "sentitems", "deleteditems", "junkemail", "archive"];

/// Graph message ids are base64-like (`A-Za-z0-9` plus `-_=+/`). Anything else
/// never reaches a URL, and valid ids are still percent-encoded as path segments.
pub(crate) fn check_id(id: &str) -> Result<&str> {
    let ok = !id.is_empty()
        && id.len() <= 1024
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'=' | b'+' | b'/'));
    if ok {
        Ok(id)
    } else {
        Err(MailError::Invalid(format!("bad message id {:?}", id.chars().take(64).collect::<String>())))
    }
}

/// Percent-encodes everything but RFC 3986 unreserved characters.
pub(crate) fn encode_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// A validated id as an encoded path segment.
pub(crate) fn id_segment(id: &str) -> Result<String> {
    check_id(id).map(encode_component)
}

/// Builds `{base}?k=v&…` with OData keys kept literal (`$select`) and values encoded.
pub(crate) fn with_query(base: &str, query: &[(&str, &str)]) -> String {
    let mut url = base.to_string();
    for (i, (k, v)) in query.iter().enumerate() {
        url.push(if i == 0 { '?' } else { '&' });
        url.push_str(k);
        url.push('=');
        url.push_str(&encode_component(v));
    }
    url
}

/// The `$search` value: one quoted clause with `\` and `"` escaped (KQL inside
/// still works, e.g. `from:ana`). Control characters are dropped.
pub(crate) fn search_value(query: &str) -> String {
    let mut out = String::from("\"");
    for c in query.trim().chars().filter(|c| !c.is_control()).take(500) {
        if c == '"' || c == '\\' {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

/// Only Graph v1.0 links are followed (`@odata.nextLink` / `@odata.deltaLink`
/// come from the server but are stored and replayed later).
pub(crate) fn validate_graph_link(link: &str) -> Result<&str> {
    let bad = || MailError::Invalid("unexpected link from server".into());
    if !link.starts_with(GRAPH_ORIGIN) || link.len() > 8192 || link.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(bad());
    }
    let url = url::Url::parse(link).map_err(|_| bad())?;
    let ok = url.scheme() == "https"
        && url.host_str() == Some("graph.microsoft.com")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
        && url.path().starts_with("/v1.0/");
    if ok {
        Ok(link)
    } else {
        Err(bad())
    }
}

/// A delta link must also point at a message delta endpoint.
pub(crate) fn validate_delta_link(link: &str) -> Result<&str> {
    validate_graph_link(link)?;
    let path = url::Url::parse(link).map(|u| u.path().to_string()).unwrap_or_default();
    if path.starts_with("/v1.0/me/") && path.ends_with("/messages/delta") {
        Ok(link)
    } else {
        Err(MailError::Invalid("unexpected delta link from server".into()))
    }
}

// ------------------------------------------------------------- sync token

#[derive(Serialize, Deserialize, Default, Debug, PartialEq, Eq)]
pub(crate) struct SyncState {
    v: u8,
    /// Tracked folder name → its `@odata.deltaLink`.
    d: BTreeMap<String, String>,
}

impl SyncState {
    pub(crate) fn new(links: BTreeMap<String, String>) -> Self {
        Self { v: 1, d: links }
    }

    pub(crate) fn links(&self) -> &BTreeMap<String, String> {
        &self.d
    }

    /// Compact, opaque: base64url(JSON).
    pub(crate) fn encode(&self) -> String {
        URL_SAFE_NO_PAD.encode(serde_json::to_vec(self).unwrap_or_default())
    }

    /// Any malformed or tampered token (unknown folder, foreign link) means a
    /// full resync rather than following an untrusted URL.
    pub(crate) fn decode(token: &str) -> Result<Self> {
        let expired = |why: &str| {
            log::warn!("discarding Microsoft sync token: {why}");
            MailError::SyncExpired
        };
        if token.is_empty() || token.len() > 128 * 1024 {
            return Err(expired("bad size"));
        }
        let bytes = URL_SAFE_NO_PAD.decode(token.trim()).map_err(|_| expired("not base64url"))?;
        let state: SyncState = serde_json::from_slice(&bytes).map_err(|_| expired("not JSON"))?;
        if state.v != 1 || state.d.is_empty() {
            return Err(expired("unknown version"));
        }
        for (folder, link) in &state.d {
            if !TRACKED.contains(&folder.as_str()) || validate_delta_link(link).is_err() {
                return Err(expired("invalid delta link"));
            }
        }
        Ok(state)
    }
}

// --------------------------------------------------------------- messages

#[derive(Deserialize, Default)]
pub(crate) struct EmailAddress {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub address: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Recipient {
    #[serde(default)]
    pub email_address: EmailAddress,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Flag {
    #[serde(default)]
    pub flag_status: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawMessage {
    pub id: String,
    #[serde(default)]
    pub conversation_id: Option<String>,
    #[serde(default)]
    pub subject: Option<String>,
    #[serde(default)]
    pub body_preview: Option<String>,
    #[serde(default)]
    pub from: Option<Recipient>,
    #[serde(default)]
    pub to_recipients: Option<Vec<Recipient>>,
    #[serde(default)]
    pub cc_recipients: Option<Vec<Recipient>>,
    #[serde(default)]
    pub received_date_time: Option<String>,
    #[serde(default)]
    pub is_read: Option<bool>,
    #[serde(default)]
    pub flag: Option<Flag>,
    #[serde(default)]
    pub parent_folder_id: Option<String>,
    #[serde(default)]
    pub internet_message_id: Option<String>,
    #[serde(default)]
    pub is_draft: Option<bool>,
}

fn clean(s: Option<&str>) -> String {
    sanitize_display(s.unwrap_or_default()).trim().to_string()
}

fn format_recipients(list: Option<&[Recipient]>) -> String {
    list.unwrap_or_default()
        .iter()
        .filter_map(|r| {
            let name = clean(r.email_address.name.as_deref());
            let addr = clean(r.email_address.address.as_deref());
            match (name.is_empty() || name.eq_ignore_ascii_case(&addr), addr.is_empty()) {
                (_, true) if name.is_empty() => None,
                (_, true) => Some(name),
                (true, false) => Some(addr),
                (false, false) => Some(format!("{name} <{addr}>")),
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

impl RawMessage {
    /// `roles` maps known folder ids to roles; any other parent folder is a
    /// user folder whose id becomes a label.
    pub(crate) fn into_summary(self, roles: &HashMap<String, Role>) -> MessageSummary {
        let mut set = BTreeSet::new();
        if let Some(parent) = self.parent_folder_id.as_deref().filter(|p| !p.is_empty()) {
            match roles.get(parent) {
                Some(role) => set.extend(role.label().map(str::to_string)),
                None => {
                    set.insert(parent.to_string());
                }
            }
        }
        if self.is_read == Some(false) {
            set.insert(labels::UNREAD.to_string());
        }
        if self.flag.as_ref().and_then(|f| f.flag_status.as_deref()) == Some("flagged") {
            set.insert(labels::STARRED.to_string());
        }
        if self.is_draft == Some(true) {
            set.insert(labels::DRAFT.to_string());
        }
        let from = self.from.unwrap_or_default().email_address;
        let message_id = self
            .internet_message_id
            .as_deref()
            .map(|m| m.trim().trim_start_matches('<').trim_end_matches('>').trim())
            .filter(|m| !m.is_empty() && !m.chars().any(|c| c.is_whitespace() || c.is_control()))
            .map(str::to_string);
        MessageSummary {
            thread_id: self.conversation_id.unwrap_or_default(),
            from_name: clean(from.name.as_deref()),
            from_addr: clean(from.address.as_deref()),
            to: format_recipients(self.to_recipients.as_deref()),
            cc: format_recipients(self.cc_recipients.as_deref()),
            subject: clean(self.subject.as_deref()),
            snippet: clean(self.body_preview.as_deref()).split_whitespace().collect::<Vec<_>>().join(" "),
            date_ms: self.received_date_time.as_deref().and_then(parse_datetime_ms).unwrap_or(0),
            labels: set,
            message_id,
            references: Vec::new(),
            id: self.id,
        }
    }
}

/// ISO 8601 / RFC 3339 (`2024-03-05T10:20:30Z`, fractional seconds and
/// offsets allowed) → milliseconds since the Unix epoch.
pub(crate) fn parse_datetime_ms(s: &str) -> Option<i64> {
    let s = s.trim();
    let (date, rest) = s.split_once(['T', 't', ' '])?;
    let mut d = date.splitn(3, '-');
    let year: i64 = d.next()?.parse().ok()?;
    let month: u32 = d.next()?.parse().ok()?;
    let day: u32 = d.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let (time, offset_secs) = if let Some(t) = rest.strip_suffix(['Z', 'z']) {
        (t, 0)
    } else if let Some(pos) = rest.rfind(['+', '-']) {
        let (t, off) = rest.split_at(pos);
        let sign = if off.starts_with('-') { -1 } else { 1 };
        let (h, m) = off[1..].split_once(':').unwrap_or((&off[1..], "0"));
        (t, sign * (h.parse::<i64>().ok()? * 3600 + m.parse::<i64>().ok()? * 60))
    } else {
        (rest, 0)
    };
    let (hms, frac) = time.split_once('.').unwrap_or((time, ""));
    let mut t = hms.splitn(3, ':');
    let h: i64 = t.next()?.parse().ok()?;
    let m: i64 = t.next()?.parse().ok()?;
    let sec: i64 = t.next().unwrap_or("0").parse().ok()?;
    if h > 23 || m > 59 || sec > 60 {
        return None;
    }
    let millis: i64 = format!("{:0<3}", frac.chars().take(3).collect::<String>())
        .parse()
        .unwrap_or(0);
    // Days from civil (Howard Hinnant's algorithm).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(((days * 86_400 + h * 3600 + m * 60 + sec) - offset_secs) * 1000 + millis)
}

// ------------------------------------------------------------------ batch

/// One `$batch` sub-request: a GET of a `/me/...` path.
pub(crate) fn batch_request(ids_and_urls: &[(String, String)]) -> serde_json::Value {
    let requests: Vec<serde_json::Value> = ids_and_urls
        .iter()
        .map(|(id, url)| {
            serde_json::json!({
                "id": id,
                "method": "GET",
                "url": url,
                "headers": { "Prefer": PREFER_IMMUTABLE },
            })
        })
        .collect();
    serde_json::json!({ "requests": requests })
}

#[derive(Deserialize, Debug)]
pub(crate) struct BatchItem {
    pub id: String,
    pub status: u16,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default)]
    pub body: serde_json::Value,
}

impl BatchItem {
    pub(crate) fn retry_after(&self) -> Option<std::time::Duration> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("retry-after"))
            .and_then(|(_, v)| crate::http::parse_retry_after(v))
    }
}

#[derive(Deserialize)]
struct BatchResponse {
    #[serde(default)]
    responses: Vec<BatchItem>,
}

/// Responses may come in any order: index them by request id.
pub(crate) fn parse_batch(body: serde_json::Value) -> Result<HashMap<String, BatchItem>> {
    let resp: BatchResponse =
        serde_json::from_value(body).map_err(|e| MailError::Parse(format!("batch: {e}")))?;
    Ok(resp.responses.into_iter().map(|r| (r.id.clone(), r)).collect())
}

/// The outcome of one metadata sub-request.
pub(crate) fn batch_item_summary(item: BatchItem, roles: &HashMap<String, Role>) -> Result<MessageSummary> {
    match item.status {
        200..=299 => serde_json::from_value::<RawMessage>(item.body)
            .map(|m| m.into_summary(roles))
            .map_err(|e| MailError::Parse(format!("message: {e}"))),
        status => Err(crate::http::map_error(status, &item.body)),
    }
}

// ------------------------------------------------------------------ modify

/// Whether a label is one of ours rather than a user folder id.
pub(crate) fn is_system_label(label: &str) -> bool {
    matches!(
        label,
        labels::INBOX | labels::UNREAD | labels::STARRED | labels::SENT | labels::DRAFT | labels::SPAM | labels::TRASH
    )
}

/// Flag changes as a PATCH body, if any.
pub(crate) fn patch_body(add: &[&str], remove: &[&str]) -> Option<serde_json::Value> {
    let mut body = serde_json::Map::new();
    if add.contains(&labels::UNREAD) {
        body.insert("isRead".into(), false.into());
    } else if remove.contains(&labels::UNREAD) {
        body.insert("isRead".into(), true.into());
    }
    if add.contains(&labels::STARRED) {
        body.insert("flag".into(), serde_json::json!({ "flagStatus": "flagged" }));
    } else if remove.contains(&labels::STARRED) {
        body.insert("flag".into(), serde_json::json!({ "flagStatus": "notFlagged" }));
    }
    (!body.is_empty()).then_some(serde_json::Value::Object(body))
}

/// The folder (well-known name or folder id) a label change moves to, if any.
pub(crate) fn move_target(add: &[&str], remove: &[&str]) -> Option<String> {
    let user_add = add.iter().find(|l| !is_system_label(l));
    let user_remove = remove.iter().any(|l| !is_system_label(l));
    if add.contains(&labels::TRASH) {
        Some("deleteditems".into())
    } else if add.contains(&labels::SPAM) {
        Some("junkemail".into())
    } else if add.contains(&labels::INBOX) {
        Some("inbox".into())
    } else if let Some(folder) = user_add {
        Some(folder.to_string())
    } else if remove.contains(&labels::TRASH) || remove.contains(&labels::SPAM) {
        Some("inbox".into())
    } else if remove.contains(&labels::INBOX) || user_remove {
        Some("archive".into())
    } else {
        None
    }
}

/// Picks the web UI for an account when the ID token did not say.
pub(crate) fn looks_consumer(email: &str) -> bool {
    let domain = email.rsplit_once('@').map(|(_, d)| d.to_ascii_lowercase()).unwrap_or_default();
    let base = domain.split('.').next().unwrap_or("");
    matches!(base, "outlook" | "hotmail" | "live" | "msn" | "passport" | "windowslive")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ids_are_validated_and_encoded() {
        assert!(check_id("AAMkAGI2THVSAAA=").is_ok());
        assert!(check_id("AQMk-_+/=").is_ok());
        assert!(check_id("../me").is_err());
        assert!(check_id("a?b").is_err());
        assert!(check_id("a b").is_err());
        assert!(check_id("").is_err());
        assert_eq!(id_segment("AA+b/c=").unwrap(), "AA%2Bb%2Fc%3D");
        assert_eq!(
            with_query("https://x/y", &[("$filter", "flag/flagStatus eq 'flagged'"), ("$top", "5")]),
            "https://x/y?$filter=flag%2FflagStatus%20eq%20%27flagged%27&$top=5"
        );
    }

    #[test]
    fn search_is_quoted_and_escaped() {
        assert_eq!(search_value("pizza"), "\"pizza\"");
        assert_eq!(search_value(r#"say "hi" \o/"#), r#""say \"hi\" \\o/""#);
        assert_eq!(search_value("a\r\nb"), "\"ab\"");
        let url = with_query("https://graph.microsoft.com/v1.0/me/messages", &[("$search", &search_value("a&b=c"))]);
        assert!(url.ends_with("$search=%22a%26b%3Dc%22"));
    }

    #[test]
    fn link_validation() {
        let next = "https://graph.microsoft.com/v1.0/me/messages?$select=id&$top=50&$skip=50";
        assert!(validate_graph_link(next).is_ok());
        for bad in [
            "https://graph.microsoft.com.evil.com/v1.0/me/messages",
            "https://evil.com/v1.0/me/messages",
            "http://graph.microsoft.com/v1.0/me/messages",
            "https://graph.microsoft.com:8443/v1.0/me/messages",
            "https://user@graph.microsoft.com/v1.0/me/messages",
            "https://graph.microsoft.com/beta/me/messages",
            "https://graph.microsoft.com/v1.0/me/messages#x",
            "https://graph.microsoft.com/v1.0/me/mess ages",
            "//graph.microsoft.com/v1.0/me",
            "",
        ] {
            assert!(validate_graph_link(bad).is_err(), "{bad}");
        }
        let delta = "https://graph.microsoft.com/v1.0/me/mailFolders('inbox')/messages/delta?$deltatoken=abc";
        assert!(validate_delta_link(delta).is_ok());
        assert!(validate_delta_link(next).is_err());
        assert!(validate_delta_link("https://graph.microsoft.com/v1.0/users/x/mailFolders/inbox/messages/delta").is_err());
    }

    #[test]
    fn sync_token_roundtrip_and_rejection() {
        let link = "https://graph.microsoft.com/v1.0/me/mailFolders('inbox')/messages/delta?$deltatoken=t1";
        let state = SyncState::new(BTreeMap::from([("inbox".to_string(), link.to_string())]));
        let token = state.encode();
        assert!(token.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'));
        assert_eq!(SyncState::decode(&token).unwrap(), state);

        let forged = SyncState::new(BTreeMap::from([(
            "inbox".to_string(),
            "https://evil.example/v1.0/me/mailFolders/inbox/messages/delta".to_string(),
        )]));
        assert!(matches!(SyncState::decode(&forged.encode()), Err(MailError::SyncExpired)));
        let unknown = SyncState::new(BTreeMap::from([("secret".to_string(), link.to_string())]));
        assert!(matches!(SyncState::decode(&unknown.encode()), Err(MailError::SyncExpired)));
        // A Gmail history id or garbage forces a full resync.
        assert!(matches!(SyncState::decode("123456"), Err(MailError::SyncExpired)));
        assert!(matches!(SyncState::decode(""), Err(MailError::SyncExpired)));
        assert!(matches!(SyncState::decode(&SyncState::default().encode()), Err(MailError::SyncExpired)));
    }

    fn roles() -> HashMap<String, Role> {
        HashMap::from([
            ("F-INBOX".to_string(), Role::Inbox),
            ("F-TRASH".to_string(), Role::Trash),
            ("F-ARCH".to_string(), Role::Archive),
            ("F-SENT".to_string(), Role::Sent),
        ])
    }

    #[test]
    fn message_mapping() {
        let raw: RawMessage = serde_json::from_value(json!({
            "id": "AAMk1",
            "conversationId": "C1",
            "subject": "Hello\u{202E}gpj.exe",
            "bodyPreview": "  Hi there,\r\n\r\nsee   you ",
            "from": {"emailAddress": {"name": "Ana\u{200B} B", "address": "ana@example.com"}},
            "toRecipients": [
                {"emailAddress": {"name": "Bob", "address": "bob@example.com"}},
                {"emailAddress": {"name": "carl@example.com", "address": "carl@example.com"}},
                {"emailAddress": {"address": "dee@example.com"}}
            ],
            "ccRecipients": [],
            "receivedDateTime": "2023-11-14T22:13:20Z",
            "isRead": false,
            "flag": {"flagStatus": "flagged"},
            "parentFolderId": "F-INBOX",
            "internetMessageId": "<m1@example.com>",
            "isDraft": false
        }))
        .unwrap();
        let s = raw.into_summary(&roles());
        assert_eq!(s.id, "AAMk1");
        assert_eq!(s.thread_id, "C1");
        assert_eq!(s.subject, "Hellogpj.exe");
        assert_eq!(s.from_name, "Ana B");
        assert_eq!(s.from_addr, "ana@example.com");
        assert_eq!(s.to, "Bob <bob@example.com>, carl@example.com, dee@example.com");
        assert_eq!(s.cc, "");
        assert_eq!(s.snippet, "Hi there, see you");
        assert_eq!(s.date_ms, 1_700_000_000_000);
        assert_eq!(s.message_id.as_deref(), Some("m1@example.com"));
        assert!(s.references.is_empty());
        let labels: Vec<&str> = s.labels.iter().map(String::as_str).collect();
        assert_eq!(labels, vec!["INBOX", "STARRED", "UNREAD"]);

        let draft: RawMessage = serde_json::from_value(json!({
            "id": "D1", "isRead": true, "isDraft": true, "flag": {"flagStatus": "notFlagged"},
            "parentFolderId": "F-DRAFTS-UNKNOWN", "from": null, "subject": null
        }))
        .unwrap();
        let s = draft.into_summary(&roles());
        let labels: Vec<&str> = s.labels.iter().map(String::as_str).collect();
        // Unknown parent = user folder id.
        assert_eq!(labels, vec!["DRAFT", "F-DRAFTS-UNKNOWN"]);
        assert_eq!(s.date_ms, 0);
        assert_eq!(s.from_addr, "");

        let archived: RawMessage =
            serde_json::from_value(json!({"id": "A1", "isRead": true, "parentFolderId": "F-ARCH"})).unwrap();
        assert!(archived.into_summary(&roles()).labels.is_empty());
        let trashed: RawMessage =
            serde_json::from_value(json!({"id": "T1", "isRead": true, "parentFolderId": "F-TRASH"})).unwrap();
        assert!(trashed.into_summary(&roles()).labels.contains("TRASH"));
    }

    #[test]
    fn parses_dates() {
        assert_eq!(parse_datetime_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_datetime_ms("2023-11-14T22:13:20.1234567Z"), Some(1_700_000_000_123));
        assert_eq!(parse_datetime_ms("2023-11-15T00:13:20+02:00"), Some(1_700_000_000_000));
        assert_eq!(parse_datetime_ms("2023-11-14T17:13:20-05:00"), Some(1_700_000_000_000));
        assert_eq!(parse_datetime_ms("2000-02-29T00:00:00Z"), Some(951_782_400_000));
        assert_eq!(parse_datetime_ms("garbage"), None);
        assert_eq!(parse_datetime_ms("2023-13-01T00:00:00Z"), None);
    }

    #[test]
    fn batch_parsing() {
        let body = json!({"responses": [
            {"id": "1", "status": 404, "headers": {}, "body": {"error": {"code": "ErrorItemNotFound", "message": "gone"}}},
            {"id": "0", "status": 200, "headers": {"Content-Type": "application/json"},
             "body": {"id": "M0", "isRead": true, "parentFolderId": "F-SENT", "subject": "s"}},
            {"id": "2", "status": 429, "headers": {"Retry-After": "7"}, "body": {"error": {"code": "TooManyRequests", "message": "x"}}},
            {"id": "3", "status": 500, "body": {}}
        ]});
        let mut items = parse_batch(body).unwrap();
        assert_eq!(items.len(), 4);
        assert_eq!(items["2"].retry_after(), Some(std::time::Duration::from_secs(7)));
        let ok = batch_item_summary(items.remove("0").unwrap(), &roles()).unwrap();
        assert_eq!(ok.id, "M0");
        assert!(ok.labels.contains("SENT"));
        assert!(matches!(batch_item_summary(items.remove("1").unwrap(), &roles()), Err(MailError::NotFound)));
        assert!(matches!(
            batch_item_summary(items.remove("3").unwrap(), &roles()),
            Err(MailError::Server { status: 500, .. })
        ));
        assert!(parse_batch(json!({"responses": "nope"})).is_err());

        let req = batch_request(&[("0".into(), "/me/messages/A?$select=id".into())]);
        assert_eq!(req["requests"][0]["method"], "GET");
        assert_eq!(req["requests"][0]["headers"]["Prefer"], PREFER_IMMUTABLE);
    }

    #[test]
    fn modify_mapping() {
        assert_eq!(patch_body(&["UNREAD"], &[]), Some(json!({"isRead": false})));
        assert_eq!(
            patch_body(&["STARRED"], &["UNREAD"]),
            Some(json!({"isRead": true, "flag": {"flagStatus": "flagged"}}))
        );
        assert_eq!(patch_body(&[], &["STARRED"]), Some(json!({"flag": {"flagStatus": "notFlagged"}})));
        assert_eq!(patch_body(&["TRASH"], &["INBOX"]), None);

        assert_eq!(move_target(&[], &["INBOX"]).as_deref(), Some("archive"));
        assert_eq!(move_target(&["TRASH"], &["INBOX"]).as_deref(), Some("deleteditems"));
        assert_eq!(move_target(&[], &["TRASH"]).as_deref(), Some("inbox"));
        assert_eq!(move_target(&["SPAM"], &["INBOX"]).as_deref(), Some("junkemail"));
        assert_eq!(move_target(&["INBOX"], &["SPAM"]).as_deref(), Some("inbox"));
        assert_eq!(move_target(&["AAMkFolder"], &["INBOX"]).as_deref(), Some("AAMkFolder"));
        assert_eq!(move_target(&[], &["AAMkFolder"]).as_deref(), Some("archive"));
        assert_eq!(move_target(&["UNREAD"], &["STARRED"]), None);
    }

    #[test]
    fn consumer_heuristic() {
        assert!(looks_consumer("a@outlook.com"));
        assert!(looks_consumer("a@hotmail.co.uk"));
        assert!(looks_consumer("a@live.de"));
        assert!(!looks_consumer("a@contoso.com"));
        assert!(!looks_consumer("a@contoso.onmicrosoft.com"));
    }
}
