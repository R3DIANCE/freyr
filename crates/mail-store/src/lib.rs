//! Local persistence. Non-secret state goes to JSON under the user's config
//! directory; refresh tokens go only to the OS keychain (Windows Credential
//! Manager, macOS Keychain, Secret Service on Linux).

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use mail_core::{Account, ProviderKind};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use thiserror::Error;

const APP_DIR: &str = "Freyr";
const KEYRING_SERVICE: &str = "dev.freyr";
/// Folder name used before the app was renamed to Freyr.
const LEGACY_APP_DIR: &str = "gpui-mail";

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
    #[error("corrupt data: {0}")]
    Json(#[from] serde_json::Error),
    #[error("keychain error: {0}")]
    Keyring(String),
    #[error("no configuration directory on this system")]
    NoConfigDir,
}

pub type Result<T> = std::result::Result<T, StoreError>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    #[default]
    Dark,
    Light,
}

/// The sound played when new mail arrives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NotificationSound {
    /// The system's "new mail" sound.
    #[default]
    Mail,
    /// The system's general notification sound.
    Notify,
    /// A short chime.
    Chime,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemePreference,
    pub active_account: Option<String>,
    pub sidebar_open: Option<bool>,
    /// The user chose "Skip for now" on the first-run setup screen.
    pub setup_skipped: bool,
    /// Closing the window keeps Freyr running in the system tray.
    pub close_to_tray: bool,
    /// Start with the OS session, hidden in the tray.
    pub open_at_login: bool,
    /// Desktop notifications for new mail while the window isn't focused.
    pub notifications: bool,
    /// Show sender and subject in notifications (off: "2 new messages").
    pub notification_preview: bool,
    /// Play a sound when new mail arrives.
    pub sound: bool,
    pub sound_choice: NotificationSound,
    /// Download and install updates automatically.
    pub auto_update: bool,
    /// Installed extensions and their options.
    pub extensions: Extensions,
    /// Count this copy in the public "people using Freyr" number: one
    /// anonymous request per hour, nothing else (the app's only telemetry).
    pub usage_ping: bool,
    /// Widths the user dragged the sidebar and message list to (None: default).
    pub sidebar_width: Option<f32>,
    pub list_width: Option<f32>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Extensions {
    /// Ids of installed (enabled) extensions.
    pub installed: std::collections::BTreeSet<String>,
    pub privacy_blur: PrivacyBlur,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PrivacyBlur {
    /// How long to press and hold before content is revealed.
    pub hold_ms: u32,
}

impl Default for PrivacyBlur {
    fn default() -> Self {
        Self { hold_ms: 1250 }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemePreference::default(),
            active_account: None,
            sidebar_open: None,
            setup_skipped: false,
            close_to_tray: true,
            open_at_login: false,
            notifications: true,
            notification_preview: true,
            sound: true,
            sound_choice: NotificationSound::default(),
            auto_update: true,
            extensions: Extensions::default(),
            usage_ping: true,
            sidebar_width: None,
            list_width: None,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct AccountsFile {
    #[serde(default)]
    accounts: Vec<Account>,
}

/// Handle to the app's config directory.
#[derive(Clone, Debug)]
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn open() -> Result<Self> {
        let base = dirs::config_dir().ok_or(StoreError::NoConfigDir)?;
        let dir = base.join(APP_DIR);
        // One-time move from the pre-rename folder, keeping the user's client file and settings.
        let legacy = base.join(LEGACY_APP_DIR);
        if !dir.exists() && legacy.is_dir() {
            match fs::rename(&legacy, &dir) {
                Ok(()) => log::info!("moved settings from {} to {}", legacy.display(), dir.display()),
                Err(e) => log::warn!("could not move old settings folder: {e}"),
            }
        }
        Self::at(dir)
    }

    pub fn at(dir: PathBuf) -> Result<Self> {
        fs::create_dir_all(&dir)?;
        restrict_permissions(&dir, true);
        Ok(Self { dir })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn accounts(&self) -> Vec<Account> {
        self.read::<AccountsFile>("accounts.json").accounts
    }

    pub fn save_accounts(&self, accounts: &[Account]) -> Result<()> {
        self.write(
            "accounts.json",
            &AccountsFile {
                accounts: accounts.to_vec(),
            },
        )
    }

    pub fn settings(&self) -> Settings {
        self.read("settings.json")
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        self.write("settings.json", settings)
    }

    /// Missing or unreadable files fall back to defaults (and are logged).
    fn read<T: DeserializeOwned + Default>(&self, name: &str) -> T {
        let path = self.dir.join(name);
        match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
                log::warn!("ignoring unreadable {name}: {e}");
                T::default()
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => T::default(),
            Err(e) => {
                log::warn!("cannot read {name}: {e}");
                T::default()
            }
        }
    }

    /// Atomic write: temp file, fsync, rename.
    fn write<T: Serialize>(&self, name: &str, value: &T) -> Result<()> {
        let path = self.dir.join(name);
        let tmp = self.dir.join(format!(".{name}.tmp"));
        {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(&serde_json::to_vec_pretty(value)?)?;
            file.sync_all()?;
        }
        restrict_permissions(&tmp, false);
        fs::rename(&tmp, &path)?;
        Ok(())
    }
}

#[cfg(unix)]
fn restrict_permissions(path: &Path, is_dir: bool) {
    use std::os::unix::fs::PermissionsExt;
    let mode = if is_dir { 0o700 } else { 0o600 };
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode));
}

#[cfg(not(unix))]
fn restrict_permissions(_path: &Path, _is_dir: bool) {
    // %APPDATA% is already per-user on Windows.
}

/// Account secrets in the OS keychain, one entry per account: an OAuth refresh
/// token (Gmail, Microsoft) or a password / app password (IMAP).
pub struct Secrets;

impl Secrets {
    fn entry(provider: ProviderKind, account_id: &str) -> Result<keyring::Entry> {
        let kind = match provider {
            ProviderKind::Gmail => "gmail",
            ProviderKind::Microsoft => "microsoft",
            ProviderKind::Imap => "imap",
        };
        keyring::Entry::new(KEYRING_SERVICE, &format!("{kind}:{account_id}"))
            .map_err(|e| StoreError::Keyring(e.to_string()))
    }

    pub fn save(provider: ProviderKind, account_id: &str, secret: &str) -> Result<()> {
        Self::entry(provider, account_id)?
            .set_password(secret)
            .map_err(|e| StoreError::Keyring(e.to_string()))
    }

    pub fn load(provider: ProviderKind, account_id: &str) -> Result<Option<String>> {
        match Self::entry(provider, account_id)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(StoreError::Keyring(e.to_string())),
        }
    }

    pub fn delete(provider: ProviderKind, account_id: &str) -> Result<()> {
        match Self::entry(provider, account_id)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(StoreError::Keyring(e.to_string())),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_accounts_and_settings() {
        let dir = std::env::temp_dir().join(format!("freyr-test-{}", std::process::id()));
        let store = Store::at(dir.clone()).unwrap();
        assert!(store.accounts().is_empty());
        let accounts = vec![Account {
            email: "a@example.com".into(),
            display_name: Some("A".into()),
            provider: ProviderKind::Imap,
            server: None,
        }];
        store.save_accounts(&accounts).unwrap();
        assert_eq!(store.accounts(), accounts);

        let mut settings = store.settings();
        settings.theme = ThemePreference::Light;
        store.save_settings(&settings).unwrap();
        assert_eq!(store.settings().theme, ThemePreference::Light);

        fs::write(dir.join("settings.json"), b"{not json").unwrap();
        assert_eq!(store.settings().theme, ThemePreference::Dark);
        let _ = fs::remove_dir_all(dir);
    }
}
