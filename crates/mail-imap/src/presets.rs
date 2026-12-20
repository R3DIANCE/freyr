//! Server presets for common providers, so most users only type an address and
//! an app password.
//!
//! Every entry was checked against the provider's own help pages (December 2026):
//!
//! | provider | source |
//! |----------|--------|
//! | Gmail | <https://developers.google.com/workspace/gmail/imap/imap-smtp>, <https://support.google.com/mail/answer/78892>, <https://support.google.com/accounts/answer/185833> |
//! | iCloud Mail | <https://support.apple.com/en-us/102525>, <https://support.apple.com/en-us/102654> |
//! | Yahoo | <https://help.yahoo.com/kb/SLN4075.html>, <https://help.yahoo.com/kb/SLN15241.html> |
//! | AOL | <https://help.aol.com/articles/how-do-i-use-other-email-applications-to-send-and-receive-my-aol-mail> |
//! | Fastmail | <https://www.fastmail.com/help/articles/1500000278342> |
//! | Zoho Mail | <https://www.zoho.com/mail/help/imap-access.html> |
//! | GMX | <https://support.gmx.com/pop-imap/imap/server.html>, <https://hilfe.gmx.net/pop-imap/imap/imap-serverdaten.html> |
//! | mail.com | <https://support.mail.com/pop-imap/imap/server.html> |
//! | Yandex | <https://yandex.com/support/yandex-360/customers/mail/en/mail-clients/others> |
//! | Proton Mail Bridge | <https://proton.me/support/mail/bridge/common-issues-questions> |
//!
//! Outlook.com / Hotmail is deliberately absent: Microsoft turned off password
//! (basic auth) IMAP and SMTP for personal accounts on 16 September 2024, and
//! app passwords do not work around it. The app signs those accounts in with
//! Microsoft Graph instead; [`oauth_only`] tells the UI so.

use mail_core::{Endpoint, Security};

/// A `const`-friendly [`Endpoint`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PresetEndpoint {
    pub host: &'static str,
    pub port: u16,
    pub security: Security,
}

impl PresetEndpoint {
    pub const fn tls(host: &'static str, port: u16) -> Self {
        Self { host, port, security: Security::Tls }
    }

    pub const fn starttls(host: &'static str, port: u16) -> Self {
        Self { host, port, security: Security::StartTls }
    }

    pub fn to_endpoint(self) -> Endpoint {
        Endpoint {
            host: self.host.to_string(),
            port: self.port,
            security: self.security,
        }
    }
}

/// Connection defaults for one provider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preset {
    /// Stable identifier, e.g. `"icloud"`.
    pub id: &'static str,
    /// Display name, e.g. `"iCloud Mail"`.
    pub name: &'static str,
    /// Address domains served by this provider (lowercase).
    pub domains: &'static [&'static str],
    pub imap: PresetEndpoint,
    pub smtp: PresetEndpoint,
    /// Official page where the user creates an app password.
    pub app_password_url: Option<&'static str>,
    /// One sentence on how to get the password to type.
    pub help: &'static str,
    /// The provider files a copy of mail sent over SMTP in Sent by itself, so
    /// the client must not APPEND another one.
    pub saves_sent: bool,
}

impl Preset {
    /// True for the "Custom server" entry, whose hosts the user fills in.
    pub fn is_custom(&self) -> bool {
        self.id == CUSTOM_ID
    }
}

/// Id of the "Custom server" entry.
pub const CUSTOM_ID: &str = "custom";

static PRESETS: &[Preset] = &[
    Preset {
        id: "gmail",
        name: "Gmail",
        domains: &["gmail.com", "googlemail.com"],
        imap: PresetEndpoint::tls("imap.gmail.com", 993),
        smtp: PresetEndpoint::tls("smtp.gmail.com", 465),
        app_password_url: Some("https://myaccount.google.com/apppasswords"),
        help: "Turn on 2-Step Verification for your Google Account, then create an app password at myaccount.google.com/apppasswords and paste it here.",
        // "Sent messages are automatically copied to the Sent folder if your
        // email client uses SMTP" (support.google.com/mail/answer/78892).
        saves_sent: true,
    },
    Preset {
        id: "icloud",
        name: "iCloud Mail",
        domains: &["icloud.com", "me.com", "mac.com"],
        imap: PresetEndpoint::tls("imap.mail.me.com", 993),
        smtp: PresetEndpoint::starttls("smtp.mail.me.com", 587),
        app_password_url: Some("https://account.apple.com/account/manage"),
        help: "With two-factor authentication on, sign in at account.apple.com, open Sign-In and Security > App-Specific Passwords and generate one for Freyr.",
        saves_sent: false,
    },
    Preset {
        id: "yahoo",
        name: "Yahoo Mail",
        domains: &[
            "yahoo.com", "ymail.com", "rocketmail.com", "yahoo.co.uk", "yahoo.fr", "yahoo.de",
            "yahoo.es", "yahoo.it", "yahoo.ca", "yahoo.com.au", "yahoo.co.jp", "yahoo.co.in",
            "yahoo.com.br",
        ],
        imap: PresetEndpoint::tls("imap.mail.yahoo.com", 993),
        smtp: PresetEndpoint::tls("smtp.mail.yahoo.com", 465),
        app_password_url: Some("https://login.yahoo.com/account/security"),
        help: "Open Yahoo Account Security, choose Generate app password (under External connections) and paste the generated password here.",
        saves_sent: false,
    },
    Preset {
        id: "aol",
        name: "AOL Mail",
        domains: &["aol.com", "aim.com", "love.com", "ygm.com", "games.com", "wow.com"],
        imap: PresetEndpoint::tls("imap.aol.com", 993),
        smtp: PresetEndpoint::tls("smtp.aol.com", 465),
        app_password_url: Some("https://login.aol.com/account/security"),
        help: "Open AOL Account Security, choose Generate app password and paste the generated password here.",
        saves_sent: false,
    },
    Preset {
        id: "fastmail",
        name: "Fastmail",
        domains: &["fastmail.com", "fastmail.fm", "fastmail.net", "fastmail.org", "messagingengine.com"],
        imap: PresetEndpoint::tls("imap.fastmail.com", 993),
        smtp: PresetEndpoint::tls("smtp.fastmail.com", 465),
        app_password_url: Some("https://app.fastmail.com/settings/security/apps"),
        help: "In Fastmail open Settings > Privacy & Security > Manage app passwords and create one with IMAP and SMTP access (not available on Basic plans).",
        saves_sent: false,
    },
    Preset {
        id: "zoho",
        name: "Zoho Mail",
        domains: &["zoho.com", "zohomail.com"],
        imap: PresetEndpoint::tls("imap.zoho.com", 993),
        smtp: PresetEndpoint::tls("smtp.zoho.com", 465),
        app_password_url: Some("https://accounts.zoho.com/home#security/app_password"),
        help: "Enable IMAP access in Zoho Mail settings, then generate an app-specific password under Security > App Passwords at accounts.zoho.com (custom-domain organizations use imappro.zoho.com / smtppro.zoho.com).",
        saves_sent: false,
    },
    Preset {
        id: "gmx-com",
        name: "GMX (gmx.com)",
        domains: &["gmx.com", "gmx.us", "gmx.co.uk"],
        imap: PresetEndpoint::tls("imap.gmx.com", 993),
        smtp: PresetEndpoint::starttls("mail.gmx.com", 587),
        app_password_url: Some("https://support.gmx.com/security/2fa/application-specific-passwords.html"),
        help: "Turn on IMAP access in GMX settings (POP3 & IMAP), and if two-factor authentication is on create an application-specific password under Security Options.",
        saves_sent: false,
    },
    Preset {
        id: "gmx-net",
        name: "GMX (gmx.net / gmx.de)",
        domains: &["gmx.net", "gmx.de", "gmx.at", "gmx.ch"],
        imap: PresetEndpoint::tls("imap.gmx.net", 993),
        smtp: PresetEndpoint::starttls("mail.gmx.net", 587),
        app_password_url: Some("https://hilfe.gmx.net/sicherheit/2fa/anwendungsspezifisches-passwort.html"),
        help: "Turn on IMAP access in GMX settings (POP3/IMAP Abruf), and if two-factor authentication is on create an application-specific password under Sicherheit.",
        saves_sent: false,
    },
    Preset {
        id: "mailcom",
        name: "mail.com",
        domains: &[
            "mail.com", "email.com", "usa.com", "myself.com", "consultant.com", "post.com",
            "europe.com", "asia.com", "engineer.com", "dr.com", "cheerful.com", "techie.com",
        ],
        imap: PresetEndpoint::tls("imap.mail.com", 993),
        smtp: PresetEndpoint::starttls("smtp.mail.com", 587),
        app_password_url: None,
        help: "Turn on POP3 & IMAP access in mail.com settings (some plans require Premium) and use your mail.com password, or an application-specific password if two-factor authentication is on.",
        saves_sent: false,
    },
    Preset {
        id: "yandex",
        name: "Yandex Mail",
        domains: &["yandex.com", "yandex.ru", "ya.ru", "yandex.by", "yandex.kz", "yandex.ua"],
        imap: PresetEndpoint::tls("imap.yandex.com", 993),
        smtp: PresetEndpoint::tls("smtp.yandex.com", 465),
        app_password_url: Some("https://id.yandex.com/security/app-passwords"),
        help: "Allow IMAP and app passwords in Yandex Mail settings, then create a Mail app password at id.yandex.com/security/app-passwords.",
        saves_sent: false,
    },
    Preset {
        id: "proton-bridge",
        name: "Proton Mail (Bridge)",
        domains: &["proton.me", "protonmail.com", "protonmail.ch", "pm.me"],
        // Bridge listens on the loopback interface only, with a self-signed
        // certificate; see `net` for the loopback-only exception.
        imap: PresetEndpoint::starttls("127.0.0.1", 1143),
        smtp: PresetEndpoint::starttls("127.0.0.1", 1025),
        app_password_url: Some("https://proton.me/mail/bridge"),
        help: "Install and sign in to Proton Mail Bridge, then copy the password shown under your account's Mailbox details (not your Proton password).",
        // "Proton Mail Bridge will copy items into your Sent folder
        // automatically when successfully sent."
        saves_sent: true,
    },
    Preset {
        id: CUSTOM_ID,
        name: "Custom server",
        domains: &[],
        imap: PresetEndpoint::tls("", 993),
        smtp: PresetEndpoint::starttls("", 587),
        app_password_url: None,
        help: "Enter your email address and password, and Freyr finds your mail servers. Use an app password if your provider offers them.",
        saves_sent: false,
    },
];

/// Every preset, "Custom server" last.
pub fn all() -> &'static [Preset] {
    PRESETS
}

/// A preset by id.
pub fn by_id(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.id == id)
}

/// The preset whose domains include the address's domain (case-insensitive).
/// Never returns "Custom server".
pub fn for_email(email: &str) -> Option<&'static Preset> {
    let domain = domain_of(email)?;
    PRESETS
        .iter()
        .find(|p| p.domains.iter().any(|d| d.eq_ignore_ascii_case(&domain)))
}

/// For providers that only allow OAuth sign-in (no IMAP with passwords), a
/// message telling the user which sign-in to use instead.
pub fn oauth_only(email: &str) -> Option<&'static str> {
    const MICROSOFT: &[&str] = &[
        "outlook.com", "hotmail.com", "live.com", "msn.com", "passport.com",
        "outlook.co.uk", "hotmail.co.uk", "live.co.uk", "outlook.fr", "hotmail.fr", "outlook.de",
        "hotmail.de", "outlook.es", "hotmail.es", "outlook.it", "hotmail.it",
    ];
    let domain = domain_of(email)?;
    MICROSOFT
        .iter()
        .any(|d| d.eq_ignore_ascii_case(&domain))
        .then_some(
            "Outlook.com no longer accepts passwords over IMAP; sign in with Microsoft instead.",
        )
}

/// Whether the SMTP server at `host` files sent mail in Sent by itself.
/// Unknown hosts default to `false` (the client appends a copy).
pub fn saves_sent_for_host(host: &str) -> bool {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    PRESETS
        .iter()
        .filter(|p| p.saves_sent && !p.smtp.host.is_empty())
        .any(|p| {
            // Bridge is identified by its loopback address; hosted servers by name.
            p.smtp.host == host || (p.id == "gmail" && host.ends_with(".gmail.com") && host.starts_with("smtp"))
        })
}

pub(crate) fn domain_of(email: &str) -> Option<String> {
    let (_, domain) = email.trim().rsplit_once('@')?;
    let domain = domain.trim_end_matches('.').to_ascii_lowercase();
    (!domain.is_empty()).then_some(domain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_by_domain() {
        assert_eq!(for_email("someone@iCloud.com").unwrap().id, "icloud");
        assert_eq!(for_email("a@me.com").unwrap().id, "icloud");
        assert_eq!(for_email("x@gmail.com").unwrap().imap.host, "imap.gmail.com");
        assert_eq!(for_email("x@gmx.de").unwrap().id, "gmx-net");
        assert_eq!(for_email("x@gmx.com").unwrap().id, "gmx-com");
        assert_eq!(for_email("x@pm.me").unwrap().imap.port, 1143);
        assert!(for_email("x@example.org").is_none());
        assert!(for_email("not-an-address").is_none());
        // Outlook is not offered as an IMAP preset.
        assert!(for_email("x@outlook.com").is_none());
        assert!(oauth_only("x@Hotmail.com").is_some());
        assert!(oauth_only("x@fastmail.com").is_none());
    }

    #[test]
    fn table_is_consistent() {
        let mut ids = std::collections::HashSet::new();
        for p in all() {
            assert!(ids.insert(p.id), "duplicate id {}", p.id);
            assert!(!p.help.is_empty());
            if !p.is_custom() {
                assert!(!p.imap.host.is_empty() && !p.smtp.host.is_empty());
                assert!(!p.domains.is_empty());
                assert!(p.domains.iter().all(|d| *d == d.to_ascii_lowercase()));
            }
            if let Some(url) = p.app_password_url {
                assert!(url.starts_with("https://"));
            }
        }
        assert!(all().last().unwrap().is_custom());
        assert!(by_id(CUSTOM_ID).is_some());
    }

    #[test]
    fn sent_copy_policy() {
        assert!(saves_sent_for_host("smtp.gmail.com"));
        assert!(saves_sent_for_host("SMTP.GMAIL.COM."));
        assert!(saves_sent_for_host("127.0.0.1"));
        assert!(!saves_sent_for_host("smtp.mail.me.com"));
        assert!(!saves_sent_for_host("mail.example.org"));
        assert!(!saves_sent_for_host("evilgmail.com"));
    }
}
