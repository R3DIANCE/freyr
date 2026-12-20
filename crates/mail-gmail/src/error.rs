use thiserror::Error;

/// Errors surfaced by the Gmail layer. Messages never contain tokens or secrets.
#[derive(Debug, Error)]
pub enum GmailError {
    /// The refresh token was revoked or expired: the user must sign in again.
    #[error("Sign-in required: {0}")]
    Auth(String),
    #[error("Network problem: {0}")]
    Network(String),
    #[error("Gmail returned {status}: {message}")]
    Api { status: u16, message: String },
    #[error("Not found")]
    NotFound,
    /// The stored history id is too old; a full resync is needed.
    #[error("Sync history expired")]
    HistoryExpired,
    #[error("Unexpected data from Gmail: {0}")]
    Parse(String),
    #[error("Configuration error: {0}")]
    Config(String),
    #[error("Sign-in was cancelled or timed out")]
    Cancelled,
    #[error("{0}")]
    Invalid(String),
}

impl GmailError {
    pub fn needs_reauth(&self) -> bool {
        matches!(self, GmailError::Auth(_))
    }

    /// Worth retrying later without user action.
    pub fn is_transient(&self) -> bool {
        match self {
            GmailError::Network(_) => true,
            GmailError::Api { status, .. } => *status == 429 || *status >= 500,
            _ => false,
        }
    }
}

pub type Result<T> = std::result::Result<T, GmailError>;

/// From the shared MIME layer.
impl From<mail_core::MailError> for GmailError {
    fn from(e: mail_core::MailError) -> Self {
        match e {
            mail_core::MailError::Parse(m) => GmailError::Parse(m),
            other => GmailError::Invalid(other.to_string()),
        }
    }
}

/// To the provider-neutral error used by the app.
impl From<GmailError> for mail_core::MailError {
    fn from(e: GmailError) -> Self {
        use mail_core::MailError as M;
        match e {
            GmailError::Auth(m) => M::Auth(m),
            GmailError::Network(m) => M::Network(m),
            GmailError::Api { status, message } => M::Server { status, message },
            GmailError::NotFound => M::NotFound,
            GmailError::HistoryExpired => M::SyncExpired,
            GmailError::Parse(m) => M::Parse(m),
            GmailError::Config(m) => M::Config(m),
            GmailError::Cancelled => M::Cancelled,
            GmailError::Invalid(m) => M::Invalid(m),
        }
    }
}
