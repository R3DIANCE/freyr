//! Provider registry: which mail services are configured, how a saved account is
//! reconnected, and how a new one signs in. Everything above this module talks to
//! `dyn MailBackend` and never to a concrete provider.

use std::{
    path::Path,
    sync::{atomic::AtomicBool, Arc},
    time::Duration,
};

use mail_core::{Account, MailBackend, MailError, MailResult, Profile, ProviderKind, ServerSettings};
use mail_gmail::{oauth as google_oauth, GmailClient, OAuthClient};
use mail_microsoft::{MicrosoftBackend, MsClient, OnRotate};
use mail_store::Secrets;

pub type Backend = Arc<dyn MailBackend>;

/// OAuth app registrations found on this machine.
#[derive(Default)]
pub struct Providers {
    pub google: Option<OAuthClient>,
    pub google_error: Option<String>,
    pub microsoft: Option<MsClient>,
    pub microsoft_error: Option<String>,
}

impl Providers {
    pub fn discover(config_dir: &Path) -> Self {
        let mut this = Self::default();
        match OAuthClient::discover(config_dir) {
            Ok(client) => this.google = client,
            Err(e) => this.google_error = Some(e.to_string()),
        }
        match MsClient::discover(config_dir) {
            Ok(client) => this.microsoft = client,
            Err(e) => this.microsoft_error = Some(e.to_string()),
        }
        this
    }

    /// Reconnects a saved account from its keychain secret. No network I/O.
    pub fn restore(&self, account: &Account, secret: String) -> Option<Backend> {
        match account.provider {
            ProviderKind::Gmail => {
                let oauth = self.google.clone()?;
                Some(Arc::new(GmailClient::new(oauth, account.email.clone(), secret)))
            }
            ProviderKind::Microsoft => {
                let client = self.microsoft.clone()?;
                let rotate = persist_rotation(account.id().to_string());
                Some(Arc::new(MicrosoftBackend::new(client, account.email.clone(), secret, rotate)))
            }
            ProviderKind::Imap => {
                let settings = account.server.clone()?;
                Some(Arc::new(mail_imap::ImapBackend::new(settings, account.email.clone(), secret)))
            }
        }
    }

    /// Starts a browser sign-in. The returned waiter blocks, so run it on the
    /// background executor.
    pub fn begin_oauth(&self, kind: ProviderKind, login_hint: Option<&str>) -> MailResult<PendingSignIn> {
        match kind {
            ProviderKind::Gmail => {
                let client = self
                    .google
                    .clone()
                    .ok_or_else(|| MailError::Config("No Google client configured".into()))?;
                let pending = google_oauth::begin(&client, login_hint).map_err(MailError::from)?;
                Ok(PendingSignIn {
                    url: pending.url.clone(),
                    wait: Box::new(move |timeout, cancel| {
                        let tokens = pending.wait(timeout, cancel).map_err(MailError::from)?;
                        let (client, profile) = GmailClient::connect(client, tokens).map_err(MailError::from)?;
                        let profile = Profile {
                            email: profile.email,
                            display_name: profile.display_name,
                            sync_token: profile.history_id,
                        };
                        Ok((Arc::new(client) as Backend, profile))
                    }),
                })
            }
            ProviderKind::Microsoft => {
                let client = self
                    .microsoft
                    .clone()
                    .ok_or_else(|| MailError::Config("No Microsoft client ID configured".into()))?;
                let pending = mail_microsoft::oauth::begin(&client, login_hint)?;
                Ok(PendingSignIn {
                    url: pending.url.clone(),
                    wait: Box::new(move |timeout, cancel| {
                        let tokens = pending.wait(timeout, cancel)?;
                        // The account id is unknown until the profile arrives, so
                        // rotations during the first sync are written once it is.
                        let id = Arc::new(std::sync::Mutex::new(None::<String>));
                        let slot = id.clone();
                        let rotate: OnRotate = Arc::new(move |token: &str| {
                            if let Some(id) = slot.lock().ok().and_then(|g| g.clone()) {
                                if let Err(e) = Secrets::save(ProviderKind::Microsoft, &id, token) {
                                    log::warn!("keychain: {e}");
                                }
                            }
                        });
                        let (backend, profile) = MicrosoftBackend::connect(client, tokens, rotate)?;
                        if let Ok(mut g) = id.lock() {
                            *g = Some(profile.email.to_lowercase());
                        }
                        Ok((Arc::new(backend) as Backend, profile))
                    }),
                })
            }
            ProviderKind::Imap => Err(MailError::Invalid("IMAP accounts use a password".into())),
        }
    }

    /// Validates a pasted Application (client) ID and saves it to the config dir.
    pub fn save_microsoft_client_id(&mut self, config_dir: &Path, id: &str) -> Result<(), String> {
        let client = MsClient::new(id).map_err(|_| "That doesn't look like an Application (client) ID".to_string())?;
        let path = config_dir.join(mail_microsoft::CLIENT_ID_FILE);
        let tmp = config_dir.join(".microsoft_client_id.tmp");
        std::fs::write(&tmp, id.trim().to_lowercase()).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
        self.microsoft = Some(client);
        self.microsoft_error = None;
        Ok(())
    }
}

/// Microsoft rotates refresh tokens; keep the keychain copy current.
fn persist_rotation(account_id: String) -> OnRotate {
    Arc::new(move |token: &str| {
        if let Err(e) = Secrets::save(ProviderKind::Microsoft, &account_id, token) {
            log::warn!("keychain: {e}");
        }
    })
}

type Waiter = Box<dyn FnOnce(Duration, &AtomicBool) -> MailResult<(Backend, Profile)> + Send>;

pub struct PendingSignIn {
    pub url: String,
    wait: Waiter,
}

impl PendingSignIn {
    pub fn wait(self, timeout: Duration, cancel: &AtomicBool) -> MailResult<(Backend, Profile)> {
        (self.wait)(timeout, cancel)
    }
}

/// Signs in to an IMAP + SMTP server with a password or app password.
pub fn connect_imap(settings: ServerSettings, email: String, password: String) -> MailResult<(Backend, Profile)> {
    let (backend, profile) = mail_imap::ImapBackend::connect(settings, email, password)?;
    Ok((Arc::new(backend), profile))
}
