//! Building IMAP command arguments safely.
//!
//! Every user- or server-controlled string that ends up in a command goes
//! through here: CR, LF and NUL are always rejected (they would end or corrupt
//! the command line), strings are quoted with `\` and `"` escaped, and
//! non-ASCII search text is sent as a literal.

use mail_core::{MailError, MailResult};

/// Longest search text accepted.
const MAX_SEARCH_CHARS: usize = 256;
/// Longest mailbox name accepted (servers rarely allow more than a few hundred).
const MAX_MAILBOX_LEN: usize = 1024;

/// How the server accepts literals inside a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Literals {
    /// RFC 7888 `LITERAL+`: `{n+}` literals of any size, no round trip.
    Plus,
    /// RFC 7888 `LITERAL-`: `{n+}` literals up to 4096 bytes.
    Minus,
    /// Only synchronizing literals.
    Sync,
}

/// Rejects characters that can never appear inside an IMAP argument.
pub fn reject_controls(s: &str, what: &str) -> MailResult<()> {
    if s.contains(['\r', '\n', '\0']) {
        return Err(MailError::Invalid(format!("{what} contains a line break or NUL")));
    }
    Ok(())
}

/// Validates a raw mailbox name as listed by the server: ASCII (servers send
/// modified UTF-7), no control characters, bounded length.
pub fn validate_mailbox(name: &str) -> MailResult<()> {
    if name.is_empty() || name.len() > MAX_MAILBOX_LEN {
        return Err(MailError::Invalid("invalid folder name".into()));
    }
    if !name.bytes().all(|b| (0x20..0x7f).contains(&b)) {
        return Err(MailError::Invalid("invalid folder name".into()));
    }
    Ok(())
}

/// Escapes for the inside of a quoted string (without the surrounding quotes).
pub fn escape_quoted(s: &str) -> MailResult<String> {
    reject_controls(s, "argument")?;
    Ok(s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// An IMAP quoted string. Only for ASCII text; see [`SearchQuery`] for the rest.
pub fn quote(s: &str) -> MailResult<String> {
    if !s.is_ascii() {
        return Err(MailError::Invalid("non-ASCII text cannot be quoted".into()));
    }
    Ok(format!("\"{}\"", escape_quoted(s)?))
}

/// A quoted mailbox name for commands that do not quote it themselves.
pub fn quote_mailbox(name: &str) -> MailResult<String> {
    validate_mailbox(name)?;
    quote(name)
}

/// Search keys for a `UID SEARCH`, ready to be appended after `UID SEARCH`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchQuery {
    /// Needs `CHARSET UTF-8` before any other key.
    utf8: bool,
    keys: String,
}

impl SearchQuery {
    /// Keys without user text, e.g. `FLAGGED`.
    pub fn keys(keys: &str) -> Self {
        Self {
            utf8: false,
            keys: keys.to_string(),
        }
    }

    /// The full argument list: `[CHARSET UTF-8] <prefix> <keys>`.
    pub fn render(&self, prefix: &str) -> String {
        let mut out = String::new();
        if self.utf8 {
            out.push_str("CHARSET UTF-8 ");
        }
        if !prefix.is_empty() {
            out.push_str(prefix);
            out.push(' ');
        }
        out.push_str(&self.keys);
        out
    }

    /// A text search over subject, sender and full text, or Gmail's own
    /// syntax through `X-GM-RAW` when `gmail` is set.
    pub fn text(query: &str, literals: Literals, gmail: bool) -> MailResult<Self> {
        // Checked before trimming so a trailing CR/LF is refused, not silently cut.
        reject_controls(query, "search text")?;
        let query = query.trim();
        if query.is_empty() {
            return Err(MailError::Invalid("empty search".into()));
        }
        if query.chars().count() > MAX_SEARCH_CHARS {
            return Err(MailError::Invalid("search text is too long".into()));
        }
        if query.chars().any(char::is_control) {
            return Err(MailError::Invalid("search text contains control characters".into()));
        }
        let utf8 = !query.is_ascii();
        let s = if utf8 {
            match literals {
                // Non-synchronizing literal: the command can still be sent in
                // one write. The text has no CR/LF, so it cannot break framing.
                Literals::Plus | Literals::Minus => format!("{{{}+}}\r\n{}", query.len(), query),
                // Without LITERAL+ the client library cannot wait for the
                // server's continuation, so fall back to an 8-bit quoted
                // string with CHARSET UTF-8, which most servers accept.
                Literals::Sync => format!("\"{}\"", escape_quoted(query)?),
            }
        } else {
            quote(query)?
        };
        let keys = if gmail {
            format!("X-GM-RAW {s}")
        } else {
            format!("OR SUBJECT {s} OR FROM {s} TEXT {s}")
        };
        Ok(Self { utf8, keys })
    }
}

/// Compresses UIDs into an IMAP sequence set (`1:3,7,9:10`).
pub fn uid_set(uids: &[u32]) -> String {
    let mut sorted: Vec<u32> = uids.iter().copied().filter(|u| *u != 0).collect();
    sorted.sort_unstable();
    sorted.dedup();
    let mut out = String::new();
    let mut i = 0;
    while i < sorted.len() {
        let start = sorted[i];
        let mut end = start;
        while i + 1 < sorted.len() && sorted[i + 1] == end + 1 {
            i += 1;
            end = sorted[i];
        }
        if !out.is_empty() {
            out.push(',');
        }
        if start == end {
            out.push_str(&start.to_string());
        } else {
            out.push_str(&format!("{start}:{end}"));
        }
        i += 1;
    }
    out
}

/// Validates a server host name or IP address: no scheme, path, user info or
/// whitespace. IPv6 literals may be given with or without brackets. Returns
/// the host without brackets.
pub fn validate_host(host: &str) -> MailResult<String> {
    let bad = |why: &str| MailError::Config(format!("invalid server name: {why}"));
    let host = host.trim();
    if host.is_empty() {
        return Err(bad("empty"));
    }
    let bare = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host);
    if bare.parse::<std::net::IpAddr>().is_ok() {
        return Ok(bare.to_string());
    }
    if bare.len() > 253 || bare.contains("://") {
        return Err(bad("use just the host name, e.g. imap.example.com"));
    }
    let label_ok = |l: &str| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    };
    let name = bare.strip_suffix('.').unwrap_or(bare);
    if !name.split('.').all(label_ok) {
        return Err(bad("use just the host name, e.g. imap.example.com"));
    }
    Ok(name.to_ascii_lowercase())
}

pub fn validate_port(port: u16) -> MailResult<()> {
    if port == 0 {
        return Err(MailError::Config("invalid port 0".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting() {
        assert_eq!(quote("plain").unwrap(), "\"plain\"");
        assert_eq!(quote(r#"a"b\c"#).unwrap(), r#""a\"b\\c""#);
        assert!(quote("a\r\nb").is_err());
        assert!(quote("a\0b").is_err());
        assert!(quote("ü").is_err());
        assert!(quote_mailbox("INBOX\r\nA2 LOGOUT").is_err());
        assert!(quote_mailbox("").is_err());
        assert_eq!(quote_mailbox("[Gmail]/All Mail").unwrap(), "\"[Gmail]/All Mail\"");
    }

    #[test]
    fn search_ascii() {
        let q = SearchQuery::text(r#" say "hi" \ "#, Literals::Sync, false).unwrap();
        let s = r#""say \"hi\" \\""#;
        assert_eq!(q.render("UID 1:5 UNDELETED"), format!("UID 1:5 UNDELETED OR SUBJECT {s} OR FROM {s} TEXT {s}"));
        let g = SearchQuery::text("from:bob has:attachment", Literals::Plus, true).unwrap();
        assert_eq!(g.render(""), "X-GM-RAW \"from:bob has:attachment\"");
    }

    #[test]
    fn search_non_ascii_uses_literals() {
        let q = SearchQuery::text("grüße", Literals::Plus, false).unwrap();
        let r = q.render("UNDELETED");
        assert!(r.starts_with("CHARSET UTF-8 UNDELETED OR SUBJECT {7+}\r\ngrüße OR FROM"));
        let q = SearchQuery::text("grüße", Literals::Sync, false).unwrap();
        assert!(q.render("").starts_with("CHARSET UTF-8 OR SUBJECT \"grüße\""));
    }

    #[test]
    fn search_rejects_injection() {
        for bad in [
            "x\r\nA1 DELETE INBOX",
            "x\nfoo",
            "x\rfoo",
            "x\0",
            "ü\r\n",
            "tab\there",
            "",
            "   ",
        ] {
            assert!(SearchQuery::text(bad, Literals::Plus, false).is_err(), "{bad:?}");
        }
        assert!(SearchQuery::text(&"a".repeat(257), Literals::Plus, false).is_err());
    }

    #[test]
    fn uid_sets() {
        assert_eq!(uid_set(&[5, 1, 2, 3, 9, 10, 3, 0]), "1:3,5,9:10");
        assert_eq!(uid_set(&[]), "");
        assert_eq!(uid_set(&[7]), "7");
    }

    #[test]
    fn hosts() {
        assert_eq!(validate_host(" IMAP.Example.com ").unwrap(), "imap.example.com");
        assert_eq!(validate_host("127.0.0.1").unwrap(), "127.0.0.1");
        assert_eq!(validate_host("[::1]").unwrap(), "::1");
        assert_eq!(validate_host("::1").unwrap(), "::1");
        for bad in ["", "imaps://imap.x.com", "imap.x.com/path", "a b.com", "user@host", "-x.com", "x..com", "host:993"] {
            assert!(validate_host(bad).is_err(), "{bad}");
        }
        assert!(validate_port(0).is_err());
        assert!(validate_port(993).is_ok());
    }
}
