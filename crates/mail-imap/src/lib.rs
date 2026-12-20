//! Generic IMAP + SMTP backend with provider presets (iCloud, Yahoo, Fastmail, ...).
//!
//! [`ImapBackend`] implements [`mail_core::MailBackend`] for any IMAP4rev1
//! server plus SMTP submission. Folders and flags are mapped onto the label
//! model described in `mail_core::backend`:
//!
//! - special folders come from RFC 6154 SPECIAL-USE, or well-known names;
//! - user folders are labels whose id is the raw folder name;
//! - `\Seen` absent is `UNREAD`, `\Flagged` is `STARRED`;
//! - message ids are `base64url(folder).uidvalidity.uid` (see [`ids`]).
//!
//! Extensions used when the server offers them, with fallbacks:
//! `MOVE` (else COPY + `\Deleted` + `UID EXPUNGE`), `UIDPLUS` (else drafts are
//! found by Message-ID and deletions only set `\Deleted`), `CONDSTORE`
//! (else flag changes are found by comparing a window of recent messages),
//! `LITERAL+`/`LITERAL-` (for non-ASCII search), `SPECIAL-USE`, and Gmail's
//! `X-GM-EXT-1` (`X-GM-LABELS`, `X-GM-RAW`).
//!
//! Everything blocks; call it from a background executor.

mod backend;
pub mod discover;
mod folders;
pub mod ids;
mod net;
pub mod presets;
mod query;
mod session;
mod sync;
pub mod utf7;

pub use backend::{validate_settings, ImapBackend};
pub use discover::{discover, Discovered};
pub use presets::{Preset, PresetEndpoint};
