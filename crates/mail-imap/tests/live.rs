//! Read-only test against a real account. Skipped unless these are set:
//!
//! - `FREYR_IMAP_TEST_EMAIL`, `FREYR_IMAP_TEST_PASSWORD` (an app password)
//! - either a preset domain in the address, or `FREYR_IMAP_TEST_IMAP_HOST`,
//!   `FREYR_IMAP_TEST_IMAP_PORT`, `FREYR_IMAP_TEST_SMTP_HOST`,
//!   `FREYR_IMAP_TEST_SMTP_PORT` (`FREYR_IMAP_TEST_STARTTLS=1` for STARTTLS on both)
//!
//! It only reads: connect, labels, list Inbox, metadata, one body, changes.

use mail_core::{Endpoint, MailBackend, Mailbox, Security, ServerSettings};
use mail_imap::{presets, ImapBackend};

fn env(name: &str) -> Option<String> {
    std::env::var(format!("FREYR_IMAP_TEST_{name}")).ok().filter(|v| !v.is_empty())
}

#[test]
fn live_account_read_only() {
    let (Some(email), Some(password)) = (env("EMAIL"), env("PASSWORD")) else {
        eprintln!("skipped: FREYR_IMAP_TEST_EMAIL / FREYR_IMAP_TEST_PASSWORD not set");
        return;
    };
    let security = if env("STARTTLS").is_some() { Security::StartTls } else { Security::Tls };
    let settings = match (env("IMAP_HOST"), presets::for_email(&email)) {
        (Some(host), _) => ServerSettings {
            imap: Endpoint {
                host,
                port: env("IMAP_PORT").and_then(|p| p.parse().ok()).unwrap_or(993),
                security,
            },
            smtp: Endpoint {
                host: env("SMTP_HOST").expect("FREYR_IMAP_TEST_SMTP_HOST"),
                port: env("SMTP_PORT").and_then(|p| p.parse().ok()).unwrap_or(465),
                security,
            },
            username: email.clone(),
        },
        (None, Some(p)) => ServerSettings {
            imap: p.imap.to_endpoint(),
            smtp: p.smtp.to_endpoint(),
            username: email.clone(),
        },
        (None, None) => panic!("no preset for this address; set FREYR_IMAP_TEST_IMAP_HOST etc."),
    };

    let (backend, profile) = ImapBackend::connect(settings, email, password).expect("connect");
    let labels = backend.labels().expect("labels");
    eprintln!("{} user folders", labels.len());
    let unread = backend.inbox_unread().expect("unread");
    eprintln!("{unread} unread");

    let page = backend.list(&Mailbox::Inbox, None, 10).expect("list");
    let meta = backend.metadata(&page.ids);
    assert_eq!(meta.len(), page.ids.len());
    for (id, m) in &meta {
        let m = m.as_ref().expect("metadata");
        assert_eq!(&m.id, id);
        assert!(m.labels.contains("INBOX"));
        assert!(!m.snippet.contains("Content-Type:"));
    }
    if let Some(next) = &page.next_page {
        let more = backend.list(&Mailbox::Inbox, Some(next), 10).expect("page 2");
        assert!(more.ids.iter().all(|id| !page.ids.contains(id)));
    }
    if let Some(id) = page.ids.first() {
        backend.body(id).expect("body");
    }
    let changes = backend.changes(&profile.sync_token).expect("changes");
    eprintln!("{} changed, {} deleted", changes.changed.len(), changes.deleted.len());
}
