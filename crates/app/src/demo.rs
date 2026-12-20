//! Screenshot fixture, compiled only with `--features demo`.
//! Fictional people and example.com addresses; no network access, nothing saved.

use std::{collections::BTreeSet, sync::Arc};

use gpui::Context;
use mail_core::{labels, Account, BodyImage, Label, Mailbox, MessageBody, MessageSummary};

use super::{AccountState, BodyState, Mail, SignIn, Status, StatusKind};
use crate::theme;

struct Sample {
    from: (&'static str, &'static str),
    subject: &'static str,
    snippet: &'static str,
    minutes_ago: i64,
    labels: &'static [&'static str],
    body: &'static str,
}

const ME: &str = "alex@example.com";

const SAMPLES: &[Sample] = &[
    Sample {
        from: ("Maya Chen", "maya@example.com"),
        subject: "Design review notes for the 0.2 release",
        snippet: "Thanks for walking us through the new sidebar. A few notes from the review below.",
        minutes_ago: 12,
        labels: &[labels::INBOX, labels::UNREAD, labels::STARRED, "Label_work"],
        body: "Hi Alex,\n\nThanks for walking us through the new sidebar. A few notes from the review:\n\n1. The account switcher feels right. Keep the unread count next to each address.\n2. Let's keep the reader plain text by default; nobody missed remote images.\n3. Keyboard shortcuts: j/k and e are already muscle memory for the team.\n\nCan you send the updated build by Thursday?\n\nMaya\n\n> On Monday, Alex wrote:\n> Here's the build with the new title bar and theme toggle.",
    },
    Sample {
        from: ("Jonas Weber", "jonas@example.com"),
        subject: "Lunch on Friday?",
        snippet: "There's a new ramen place near the office. 12:30 works for me.",
        minutes_ago: 55,
        labels: &[labels::INBOX, labels::UNREAD, "Label_personal"],
        body: "There's a new ramen place near the office. 12:30 works for me, or 1:00 if your standup runs long.\n\nJonas",
    },
    Sample {
        from: ("Build Bot", "ci@example.com"),
        subject: "✓ main passed: 42 checks in 3m 12s",
        snippet: "All checks passed on commit 8f3c2a1: Release build, tests, lint.",
        minutes_ago: 140,
        labels: &[labels::INBOX, "Label_work"],
        body: "All checks passed on commit 8f3c2a1.\n\nRelease build: ok\nTests: 142 passed\nLint: ok",
    },
    Sample {
        from: ("Priya Natarajan", "priya@example.com"),
        subject: "Re: Offline mode proposal",
        snippet: "I like the idea of caching bodies with a small LRU. Let's keep it under 64 entries.",
        minutes_ago: 60 * 5,
        labels: &[labels::INBOX, "Label_work"],
        body: "I like the idea of caching bodies with a small LRU. Let's keep it under 64 entries and drop everything on sign-out.\n\nPriya",
    },
    Sample {
        from: ("Northwind Air", "trips@example.com"),
        subject: "Your trip to Lisbon is confirmed",
        snippet: "Booking reference K7Q2LM. Check-in opens 24 hours before departure.",
        minutes_ago: 60 * 26,
        labels: &[labels::INBOX, "Label_receipts"],
        body: "Booking reference K7Q2LM.\n\nCheck-in opens 24 hours before departure.",
    },
    Sample {
        from: ("Sam Rivera", "sam@example.com"),
        subject: "Photos from the weekend",
        snippet: "Uploaded the album. The sunset ones came out great!",
        minutes_ago: 60 * 50,
        labels: &[labels::INBOX, labels::STARRED, "Label_personal"],
        body: "Uploaded the album: https://photos.example.com/albums/lisbon-weekend\n\nThe sunset ones came out great! Full-size copies are on www.example.com/sam if you want prints.\n\nשלום! התמונות מסוף השבוע מצורפות. תגיד לי מה אתה חושב.\n\nSam",
    },
    Sample {
        from: ("Open Source Weekly", "news@example.com"),
        subject: "This week: GPU-accelerated UIs in Rust",
        snippet: "A look at immediate-mode and retained-mode toolkits, and why frame time matters.",
        minutes_ago: 60 * 75,
        labels: &[labels::INBOX],
        body: "A look at immediate-mode and retained-mode toolkits, and why frame time matters.",
    },
    Sample {
        from: ("Lena Fischer", "lena@example.com"),
        subject: "Invoice #2024-118",
        snippet: "Attached is the invoice for November. Payment terms are 30 days.",
        minutes_ago: 60 * 24 * 9,
        labels: &[labels::INBOX, "Label_receipts"],
        body: "Attached is the invoice for November. Payment terms are 30 days.\n\nLena",
    },
];

impl Mail {
    pub fn demo(_cx: &mut Context<Self>) -> Self {
        if let Ok(t) = std::env::var("FREYR_THEME") {
            theme::set_dark(t != "light");
        }
        let now = jiff::Timestamp::now().as_millisecond();
        let mut acc = AccountState::new(
            Account {
                email: ME.into(),
                display_name: Some("Alex Morgan".into()),
                provider: mail_core::ProviderKind::Gmail,
                server: None,
            },
            None,
        );
        acc.needs_reauth = false;
        acc.labels = vec![
            Label { id: "Label_work".into(), name: "Work".into(), color: Some("#4a86e8".into()) },
            Label { id: "Label_personal".into(), name: "Personal".into(), color: Some("#16a765".into()) },
            Label { id: "Label_receipts".into(), name: "Receipts".into(), color: Some("#f2c960".into()) },
        ];
        for (ix, s) in SAMPLES.iter().enumerate() {
            let id = format!("demo{ix:02}");
            acc.messages.insert(
                id.clone(),
                MessageSummary {
                    id: id.clone(),
                    thread_id: id.clone(),
                    from_name: s.from.0.into(),
                    from_addr: s.from.1.into(),
                    to: ME.into(),
                    cc: String::new(),
                    subject: s.subject.into(),
                    snippet: s.snippet.into(),
                    date_ms: now - s.minutes_ago * 60_000,
                    labels: s.labels.iter().map(|l| l.to_string()).collect::<BTreeSet<_>>(),
                    message_id: None,
                    references: Vec::new(),
                },
            );
            acc.insert_body(
                id,
                BodyState::Ready(Arc::new(MessageBody {
                    text: s.body.into(),
                    // The photo message shows images: one attached, one remote.
                    images: if s.subject.starts_with("Photos") {
                        vec![BodyImage {
                            name: "sunset.jpg".into(),
                            format: "jpeg".into(),
                            data: include_bytes!("../assets/demo/sunset.jpg").as_slice().into(),
                        }]
                    } else {
                        Vec::new()
                    },
                    remote_images: if s.subject.starts_with("Photos") {
                        vec!["https://r3diance.github.io/freyr/og-image.png".into()]
                    } else {
                        Vec::new()
                    },
                    ..Default::default()
                })),
            );
        }
        acc.inbox_unread = 2;
        let second = AccountState::new(
            Account {
                email: "alex.personal@example.com".into(),
                display_name: None,
                provider: mail_core::ProviderKind::Imap,
                server: None,
            },
            None,
        );
        let mut second = second;
        second.needs_reauth = false;

        Self {
            store: None,
            settings: Default::default(),
            providers: crate::providers::Providers::default(),
            accounts: vec![acc, second],
            active: 0,
            mailbox: Mailbox::Inbox,
            selected: Some("demo00".into()),
            filter: String::new(),
            status: Status { kind: StatusKind::Ok, text: "Up to date".into() },
            sign_in: SignIn::Idle,
            _poll: None,
        }
    }
}
