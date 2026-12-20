//! The provider abstraction. Every mail service (Gmail API, Microsoft Graph,
//! IMAP/SMTP) implements [`MailBackend`]; the app only talks to this trait.
//!
//! The model is label based, like Gmail: a message carries a set of labels
//! ([`crate::labels`] system ids plus user label/folder ids). Folder-based
//! providers map their folders and flags onto that set:
//!
//! | label      | IMAP / Graph meaning                         |
//! |------------|----------------------------------------------|
//! | `INBOX`    | message is in the Inbox folder               |
//! | `UNREAD`   | `\Seen` flag absent / `isRead == false`       |
//! | `STARRED`  | `\Flagged` / `flag.flagStatus == flagged`     |
//! | `SENT`, `DRAFT`, `SPAM`, `TRASH` | the matching special folder |
//! | other id   | a user folder (IMAP path / Graph folder id)  |
//!
//! [`MailBackend::modify`] receives label changes and the backend turns them
//! into flag updates or folder moves (e.g. removing `INBOX` = archive,
//! adding `TRASH` = move to Trash).
//!
//! All methods block and are called from a background executor.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{Label, Mailbox, MessageBody, MessageSummary, OutgoingMessage};

#[derive(Debug, Error)]
pub enum MailError {
    /// Credentials rejected or expired: the user must sign in again.
    #[error("authentication failed: {0}")]
    Auth(String),
    #[error("network error: {0}")]
    Network(String),
    #[error("server error {status}: {message}")]
    Server { status: u16, message: String },
    #[error("not found")]
    NotFound,
    /// The incremental sync cursor is too old; do a full resync.
    #[error("sync state expired")]
    SyncExpired,
    #[error("unexpected response: {0}")]
    Parse(String),
    #[error("configuration error: {0}")]
    Config(String),
    #[error("cancelled")]
    Cancelled,
    #[error("{0}")]
    Invalid(String),
    #[error("not supported by this provider: {0}")]
    Unsupported(&'static str),
}

impl MailError {
    pub fn needs_reauth(&self) -> bool {
        matches!(self, MailError::Auth(_))
    }

    pub fn is_transient(&self) -> bool {
        matches!(self, MailError::Network(_))
            || matches!(self, MailError::Server { status, .. } if *status == 429 || *status >= 500)
    }
}

pub type MailResult<T> = std::result::Result<T, MailError>;

/// Which service an account uses. Stored in accounts.json.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    /// Gmail REST API with Google OAuth.
    #[default]
    Gmail,
    /// Outlook.com / Hotmail / Microsoft 365 through Microsoft Graph with OAuth.
    Microsoft,
    /// Any IMAP + SMTP server (iCloud, Yahoo, Fastmail, Gmail app password, …).
    Imap,
}

impl ProviderKind {
    pub fn title(self) -> &'static str {
        match self {
            ProviderKind::Gmail => "Gmail",
            ProviderKind::Microsoft => "Outlook / Microsoft 365",
            ProviderKind::Imap => "IMAP",
        }
    }
}

/// How a TCP connection is secured.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Security {
    /// TLS from the first byte (IMAP 993, SMTP 465).
    #[default]
    Tls,
    /// Plain connection upgraded with STARTTLS (IMAP 143, SMTP 587). Never falls back to plaintext.
    StartTls,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Endpoint {
    pub host: String,
    pub port: u16,
    #[serde(default)]
    pub security: Security,
}

/// IMAP/SMTP connection settings (no secrets; the password lives in the keychain).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ServerSettings {
    pub imap: Endpoint,
    pub smtp: Endpoint,
    /// Login name, usually the e-mail address.
    pub username: String,
}

/// Account identity returned after connecting.
#[derive(Clone, Debug)]
pub struct Profile {
    pub email: String,
    pub display_name: Option<String>,
    /// Opaque cursor for [`MailBackend::changes`].
    pub sync_token: String,
}

#[derive(Clone, Debug, Default)]
pub struct Page {
    pub ids: Vec<String>,
    pub next_page: Option<String>,
}

/// Changes since a sync token. `changed` need their metadata (re)fetched.
#[derive(Clone, Debug, Default)]
pub struct Changes {
    pub sync_token: String,
    pub changed: Vec<String>,
    pub deleted: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct DraftRef {
    pub draft_id: String,
    pub message_id: String,
}

pub trait MailBackend: Send + Sync {
    fn kind(&self) -> ProviderKind;

    /// The account's address (the account id).
    fn email(&self) -> &str;

    fn profile(&self) -> MailResult<Profile>;

    /// User labels or folders (not the system ones), sorted for display.
    fn labels(&self) -> MailResult<Vec<Label>>;

    /// Unread messages in the Inbox.
    fn inbox_unread(&self) -> MailResult<u64>;

    /// One page of message ids for a mailbox, newest first.
    /// `Mailbox::Search` uses the provider's own search syntax.
    fn list(&self, mailbox: &Mailbox, page: Option<&str>, page_size: u32) -> MailResult<Page>;

    /// Metadata for many messages, in input order. Implementations should
    /// batch or parallelize. A deleted message yields `Err(MailError::NotFound)`.
    fn metadata(&self, ids: &[String]) -> Vec<(String, MailResult<MessageSummary>)>;

    /// Full message as plain text (HTML converted; nothing remote loaded).
    fn body(&self, id: &str) -> MailResult<MessageBody>;

    /// Incremental changes since `sync_token`. `SyncExpired` means full resync.
    fn changes(&self, sync_token: &str) -> MailResult<Changes>;

    /// Applies label changes (see module docs for the folder mapping).
    fn modify(&self, id: &str, add: &[&str], remove: &[&str]) -> MailResult<()>;

    fn send(&self, msg: &OutgoingMessage) -> MailResult<()>;

    /// Creates or replaces a draft. `draft` is a known draft id; `source_message`
    /// is a message id opened from the Drafts mailbox whose draft should be replaced.
    fn save_draft(
        &self,
        draft: Option<&str>,
        source_message: Option<&str>,
        msg: &OutgoingMessage,
    ) -> MailResult<DraftRef>;

    /// Sends and removes a draft.
    fn send_draft(&self, draft_id: &str, msg: &OutgoingMessage) -> MailResult<()> {
        self.send(msg)?;
        self.delete_draft(Some(draft_id), None)
    }

    fn delete_draft(&self, draft: Option<&str>, source_message: Option<&str>) -> MailResult<()>;

    /// Revokes stored credentials at the provider, if it supports that.
    fn revoke(&self) -> MailResult<()> {
        Ok(())
    }

    /// The secret to keep in the OS keychain (refresh token or password).
    fn secret(&self) -> &str;

    /// A web link to open a message in the provider's own UI, if any.
    fn web_url(&self, message: &MessageSummary) -> Option<String> {
        let _ = message;
        None
    }

    /// Server settings to persist (IMAP only).
    fn server_settings(&self) -> Option<ServerSettings> {
        None
    }
}
