//! New-mail desktop notifications. They are silent: the sound is played by
//! [`super::sound`] so it follows Freyr's own setting.

/// Windows AppUserModelID; registered under HKCU so toasts show "Freyr".
#[cfg(windows)]
const APP_ID: &str = "Freyr.Mail";

/// One-time setup: on Windows, registers the toast identity for this user.
pub fn register() {
    #[cfg(windows)]
    {
        let key = format!(r"Software\Classes\AppUserModelId\{APP_ID}");
        if let Err(e) = super::registry::set_string(&key, "DisplayName", "Freyr") {
            log::warn!("registering notification identity: {e}");
        }
    }
}

pub struct NewMail {
    pub from: String,
    pub subject: String,
}

/// Shows a notification for newly arrived messages of one account.
/// With `preview` off, only a count is shown (nothing private on screen).
pub fn new_mail(account: &str, items: &[NewMail], preview: bool) {
    if items.is_empty() {
        return;
    }
    let clip = |s: &str, n: usize| {
        let s = crate::util::non_empty(s, "(no subject)").trim().to_string();
        if s.chars().count() > n {
            format!("{}…", s.chars().take(n).collect::<String>())
        } else {
            s
        }
    };
    let (summary, body) = match (items, preview) {
        ([one], true) => (clip(&one.from, 60), clip(&one.subject, 120)),
        (many, true) => (
            format!("{} new messages", many.len()),
            many.iter()
                .take(3)
                .map(|m| format!("{}: {}", clip(&m.from, 30), clip(&m.subject, 60)))
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        (many, false) => (
            if many.len() == 1 { "New message".to_string() } else { format!("{} new messages", many.len()) },
            account.to_string(),
        ),
    };
    let account = account.to_string();
    std::thread::spawn(move || {
        let mut n = notify_rust::Notification::new();
        n.appname("Freyr").summary(&summary).body(&body);
        #[cfg(windows)]
        n.app_id(APP_ID);
        #[cfg(not(windows))]
        n.subtitle(&account);
        let _ = &account;
        if let Err(e) = n.show() {
            log::warn!("notification: {e}");
        }
    });
}
