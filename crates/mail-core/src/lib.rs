//! Provider-agnostic mail domain model shared by the sync layer and the UI.
//!
//! Nothing in here performs I/O. Providers implement [`MailBackend`]; the model
//! is label based and folder providers map onto it (see `backend`).

mod backend;

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

pub use backend::*;

/// Gmail system label ids. Kept here because mailbox membership is label based.
pub mod labels {
    pub const INBOX: &str = "INBOX";
    pub const UNREAD: &str = "UNREAD";
    pub const STARRED: &str = "STARRED";
    pub const SENT: &str = "SENT";
    pub const DRAFT: &str = "DRAFT";
    pub const SPAM: &str = "SPAM";
    pub const TRASH: &str = "TRASH";
}

/// A connected account. The id is the primary e-mail address (stable, unique).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub email: String,
    #[serde(default)]
    pub display_name: Option<String>,
    /// Accounts saved before multi-provider support are Gmail.
    #[serde(default)]
    pub provider: ProviderKind,
    /// IMAP/SMTP settings, for `ProviderKind::Imap`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<ServerSettings>,
}

impl Account {
    pub fn id(&self) -> &str {
        &self.email
    }

    pub fn label(&self) -> &str {
        self.display_name.as_deref().unwrap_or(&self.email)
    }
}

/// A view onto an account's messages.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Mailbox {
    Inbox,
    Starred,
    Sent,
    Drafts,
    AllMail,
    Spam,
    Trash,
    /// A user label, by label id.
    Label(String),
    /// A server-side search (Gmail query syntax).
    Search(String),
}

impl Mailbox {
    pub const SYSTEM: [Mailbox; 7] = [
        Mailbox::Inbox,
        Mailbox::Starred,
        Mailbox::Sent,
        Mailbox::Drafts,
        Mailbox::AllMail,
        Mailbox::Spam,
        Mailbox::Trash,
    ];

    pub fn title(&self) -> String {
        match self {
            Mailbox::Inbox => "Inbox".into(),
            Mailbox::Starred => "Starred".into(),
            Mailbox::Sent => "Sent".into(),
            Mailbox::Drafts => "Drafts".into(),
            Mailbox::AllMail => "All Mail".into(),
            Mailbox::Spam => "Spam".into(),
            Mailbox::Trash => "Trash".into(),
            Mailbox::Label(id) => id.clone(),
            Mailbox::Search(q) => format!("Search: {q}"),
        }
    }

    /// The Gmail label whose unread count is shown next to the mailbox.
    pub fn count_label(&self) -> Option<&str> {
        match self {
            Mailbox::Inbox => Some(labels::INBOX),
            Mailbox::Spam => Some(labels::SPAM),
            Mailbox::Drafts => Some(labels::DRAFT),
            Mailbox::Label(id) => Some(id),
            _ => None,
        }
    }

    /// The label to list on the server (None lists everything but spam/trash).
    pub fn list_label(&self) -> Option<&str> {
        match self {
            Mailbox::Inbox => Some(labels::INBOX),
            Mailbox::Starred => Some(labels::STARRED),
            Mailbox::Sent => Some(labels::SENT),
            Mailbox::Drafts => Some(labels::DRAFT),
            Mailbox::Spam => Some(labels::SPAM),
            Mailbox::Trash => Some(labels::TRASH),
            Mailbox::Label(id) => Some(id),
            Mailbox::AllMail | Mailbox::Search(_) => None,
        }
    }

    /// The server-side query, for searches.
    pub fn query(&self) -> Option<&str> {
        match self {
            Mailbox::Search(q) => Some(q),
            _ => None,
        }
    }

    /// Whether a message with these labels belongs in this mailbox.
    /// Search results are tracked by id, so they never match by label.
    pub fn contains(&self, labels: &BTreeSet<String>) -> bool {
        let has = |l: &str| labels.contains(l);
        let live = !has(labels::TRASH) && !has(labels::SPAM);
        match self {
            Mailbox::Inbox => has(labels::INBOX) && live,
            Mailbox::Starred => has(labels::STARRED) && live,
            Mailbox::Sent => has(labels::SENT) && !has(labels::TRASH),
            Mailbox::Drafts => has(labels::DRAFT) && !has(labels::TRASH),
            Mailbox::AllMail => live && !has(labels::DRAFT),
            Mailbox::Spam => has(labels::SPAM),
            Mailbox::Trash => has(labels::TRASH),
            Mailbox::Label(id) => has(id) && live,
            Mailbox::Search(_) => false,
        }
    }
}

/// A user-defined label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    pub id: String,
    pub name: String,
    /// Background color chosen in Gmail, as `#rrggbb`.
    pub color: Option<String>,
}

/// Lightweight message metadata used by lists. Bodies are fetched lazily.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageSummary {
    pub id: String,
    pub thread_id: String,
    pub from_name: String,
    pub from_addr: String,
    pub to: String,
    pub cc: String,
    pub subject: String,
    pub snippet: String,
    /// Milliseconds since the Unix epoch (Gmail `internalDate`).
    pub date_ms: i64,
    pub labels: BTreeSet<String>,
    /// RFC 5322 Message-ID, used to thread replies.
    pub message_id: Option<String>,
    pub references: Vec<String>,
}

impl MessageSummary {
    pub fn is_unread(&self) -> bool {
        self.labels.contains(labels::UNREAD)
    }

    pub fn is_starred(&self) -> bool {
        self.labels.contains(labels::STARRED)
    }

    pub fn is_draft(&self) -> bool {
        self.labels.contains(labels::DRAFT)
    }

    pub fn sender(&self) -> &str {
        if self.from_name.is_empty() {
            &self.from_addr
        } else {
            &self.from_name
        }
    }
}

/// The readable content of a message.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MessageBody {
    /// Plain text. HTML-only messages are converted to text; nothing remote is loaded.
    pub text: String,
    /// Names of attachments that aren't shown as images.
    pub attachments: Vec<String>,
    /// Images carried inside the message (inline or attached), safe to show.
    pub images: Vec<BodyImage>,
    /// Remote images referenced by the HTML. Never fetched unless the user asks.
    pub remote_images: Vec<String>,
}

/// An image part of a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BodyImage {
    pub name: String,
    /// e.g. "png", "jpeg", "gif", "webp".
    pub format: String,
    pub data: std::sync::Arc<[u8]>,
}

/// A message to send or to save as a draft.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OutgoingMessage {
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub subject: String,
    pub body: String,
    pub thread_id: Option<String>,
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
}

/// Parses a comma/semicolon separated recipient list (`a@b.c, Name <d@e.f>`)
/// into bare addresses, rejecting anything that is not a plausible address.
pub fn parse_recipients(input: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for raw in input.split([',', ';']) {
        let raw = raw.trim();
        if raw.is_empty() {
            continue;
        }
        let addr = match (raw.rfind('<'), raw.rfind('>')) {
            (Some(open), Some(close)) if open < close => raw[open + 1..close].trim(),
            (None, None) => raw,
            _ => return Err(format!("“{raw}” is not a valid address")),
        };
        if !is_valid_address(addr) {
            return Err(format!("“{raw}” is not a valid address"));
        }
        out.push(addr.to_string());
    }
    Ok(out)
}

/// Conservative address check: one `@`, non-empty local part, dotted domain,
/// and no whitespace, control characters or header delimiters.
pub fn is_valid_address(addr: &str) -> bool {
    if addr.len() > 254 || addr.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    if addr.contains(['<', '>', '(', ')', ',', ';', ':', '"', '\\', '[', ']']) {
        return false;
    }
    let Some((local, domain)) = addr.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && local.len() <= 64
        && !domain.contains('@')
        && domain.contains('.')
        && !domain.starts_with(['.', '-'])
        && !domain.ends_with(['.', '-'])
        && !domain.contains("..")
}

/// Removes characters that can spoof how text renders (bidi overrides,
/// zero-width joiners) or break layout (control characters).
pub fn sanitize_display(text: &str) -> String {
    text.chars()
        .filter(|&c| {
            !matches!(c,
                '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200B}'..='\u{200F}' | '\u{FEFF}'
            ) && (c == '\n' || c == '\t' || !c.is_control())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recipients() {
        assert_eq!(
            parse_recipients("a@b.co, Jane <jane@x.org>; ").unwrap(),
            vec!["a@b.co", "jane@x.org"]
        );
        assert!(parse_recipients("bad").is_err());
        assert!(parse_recipients("a@b.co\r\nBcc: x@y.z").is_err());
        assert!(parse_recipients("a@@b.co").is_err());
    }

    #[test]
    fn mailbox_membership() {
        let set = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>();
        assert!(Mailbox::Inbox.contains(&set(&["INBOX", "UNREAD"])));
        assert!(!Mailbox::Inbox.contains(&set(&["INBOX", "TRASH"])));
        assert!(Mailbox::AllMail.contains(&set(&["Label_1"])));
        assert!(!Mailbox::AllMail.contains(&set(&["SPAM"])));
    }

    #[test]
    fn sanitizes_bidi() {
        assert_eq!(sanitize_display("ab\u{202E}cd\u{0007}"), "abcd");
    }
}
