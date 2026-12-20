//! Message ids and page tokens.
//!
//! A message id is `base64url(folder) "." uidvalidity "." uid`: URL-safe,
//! stable for as long as the folder's UIDVALIDITY holds, and self-describing
//! so no lookup table is needed. Decoding is strict: canonical base64 without
//! padding, canonical decimal numbers, non-zero values, and a folder name that
//! is safe to put in an IMAP command.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use mail_core::{MailError, MailResult};

use crate::query::validate_mailbox;

const MAX_ID_LEN: usize = 2048;

/// A message address on the server.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MessageRef {
    /// Raw (modified UTF-7) folder name, exactly as the server lists it.
    pub folder: String,
    pub uidvalidity: u32,
    pub uid: u32,
}

impl MessageRef {
    pub fn new(folder: impl Into<String>, uidvalidity: u32, uid: u32) -> Self {
        Self {
            folder: folder.into(),
            uidvalidity,
            uid,
        }
    }

    pub fn encode(&self) -> String {
        format!(
            "{}.{}.{}",
            URL_SAFE_NO_PAD.encode(self.folder.as_bytes()),
            self.uidvalidity,
            self.uid
        )
    }

    pub fn decode(id: &str) -> MailResult<Self> {
        let bad = || MailError::Invalid("malformed message id".into());
        if id.is_empty() || id.len() > MAX_ID_LEN {
            return Err(bad());
        }
        let mut parts = id.split('.');
        let (Some(folder), Some(validity), Some(uid), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(bad());
        };
        if folder.is_empty()
            || !folder
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err(bad());
        }
        let folder = URL_SAFE_NO_PAD.decode(folder).map_err(|_| bad())?;
        let folder = String::from_utf8(folder).map_err(|_| bad())?;
        validate_mailbox(&folder).map_err(|_| bad())?;
        Ok(Self {
            folder,
            uidvalidity: parse_nz_u32(validity).ok_or_else(bad)?,
            uid: parse_nz_u32(uid).ok_or_else(bad)?,
        })
    }
}

/// Parses a canonical, non-zero decimal `u32` (no sign, no leading zeros).
pub(crate) fn parse_nz_u32(s: &str) -> Option<u32> {
    if s.is_empty() || s.len() > 10 || !s.bytes().all(|b| b.is_ascii_digit()) || s.starts_with('0') {
        return None;
    }
    s.parse().ok().filter(|n| *n != 0)
}

/// Continuation for [`mail_core::MailBackend::list`]: list UIDs strictly below
/// `before` in a folder whose UIDVALIDITY is `uidvalidity`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageToken {
    pub uidvalidity: u32,
    pub before: u32,
}

impl PageToken {
    pub fn encode(&self) -> String {
        format!("{}-{}", self.uidvalidity, self.before)
    }

    pub fn decode(token: &str) -> MailResult<Self> {
        let bad = || MailError::Invalid("malformed page token".into());
        let (v, b) = token.split_once('-').ok_or_else(bad)?;
        Ok(Self {
            uidvalidity: parse_nz_u32(v).ok_or_else(bad)?,
            before: parse_nz_u32(b).ok_or_else(bad)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_round_trip() {
        for folder in ["INBOX", "[Gmail]/All Mail", "Entw&APw-rfe", "a.b.c", "Tom &- Jerry"] {
            let r = MessageRef::new(folder, 1_700_000_000, 42);
            let id = r.encode();
            assert!(id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)), "{id}");
            assert_eq!(MessageRef::decode(&id).unwrap(), r);
        }
        let max = MessageRef::new("INBOX", u32::MAX, u32::MAX);
        assert_eq!(MessageRef::decode(&max.encode()).unwrap(), max);
    }

    #[test]
    fn id_rejects_malformed() {
        let inbox = URL_SAFE_NO_PAD.encode("INBOX");
        let crlf = URL_SAFE_NO_PAD.encode("INBOX\r\nA1 DELETE x");
        let nul = URL_SAFE_NO_PAD.encode("IN\0BOX");
        let cases = [
            String::new(),
            "INBOX".into(),
            format!("{inbox}.1"),
            format!("{inbox}.1.2.3"),
            format!("{inbox}.0.5"),
            format!("{inbox}.5.0"),
            format!("{inbox}.01.5"),
            format!("{inbox}.+1.5"),
            format!("{inbox}.1. 5"),
            format!("{inbox}.4294967296.5"),
            format!("{inbox}=.1.5"),
            format!("{inbox}/.1.5"),
            format!(".1.5"),
            format!("{crlf}.1.5"),
            format!("{nul}.1.5"),
            format!("{}.1.5", URL_SAFE_NO_PAD.encode("Work/Ünïcode")),
            format!("{}.1.5", URL_SAFE_NO_PAD.encode([0xff, 0xfe])),
            "SU5CT1g.1.5x".into(),
            "x".repeat(5000),
        ];
        for id in cases {
            assert!(MessageRef::decode(&id).is_err(), "accepted {id:?}");
        }
        // Non-canonical trailing bits ("INBOY" vs "INBOX" padding bits).
        assert!(MessageRef::decode("SU5CT1h.1.5").is_err());
    }

    #[test]
    fn page_token_round_trip() {
        let t = PageToken { uidvalidity: 7, before: 1234 };
        assert_eq!(PageToken::decode(&t.encode()).unwrap(), t);
        for bad in ["", "7", "7-", "-5", "0-5", "7-0", "7-05", "a-b", "7-5-1"] {
            assert!(PageToken::decode(bad).is_err(), "{bad}");
        }
    }
}
