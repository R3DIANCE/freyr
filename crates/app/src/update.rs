//! In-app updates from GitHub Releases.
//!
//! The release workflow publishes, per platform, the bare binary
//! (`freyr-<target>[.exe]`) and an Ed25519 signature of it (`.sig`). The
//! private key lives only in the repository's Actions secrets; the public key is
//! compiled in below, so a tampered download (or a compromised mirror) is
//! rejected even though it came over HTTPS from the right host.
//!
//! Installing swaps the executable on disk in place (no installer, no admin
//! rights). The running process keeps working; the new version takes over at
//! the next relaunch, which the app does silently while it sits in the tray.

use std::{
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};

use ed25519_dalek::{Signature, VerifyingKey};
use serde::Deserialize;

pub const REPO: &str = "R3DIANCE/freyr";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// Raw Ed25519 public key matching the `UPDATE_SIGNING_KEY` Actions secret.
const PUBLIC_KEY: [u8; 32] = [
    212, 132, 183, 44, 250, 16, 214, 95, 64, 157, 118, 122, 75, 43, 33, 175, 58, 74, 37, 155, 72, 226, 57, 75,
    168, 217, 184, 173, 168, 118, 214, 13,
];

const MAX_BINARY: u64 = 256 * 1024 * 1024;
const MAX_JSON: u64 = 4 * 1024 * 1024;

/// Passed to the relaunched process so it waits for its predecessor's lock.
pub const UPDATED_ARG: &str = "--updated";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u64, pub u64, pub u64);

impl Version {
    /// Parses `1.2.3` or `v1.2.3`; pre-releases (`1.2.3-beta`) are rejected.
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim().trim_start_matches('v');
        let mut parts = s.split('.');
        let v = Version(
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
        );
        parts.next().is_none().then_some(v)
    }

    pub fn current() -> Self {
        Self::parse(CURRENT).unwrap_or(Version(0, 0, 0))
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// One published release, for the changelog and the updater.
#[derive(Clone, Debug)]
pub struct Release {
    pub version: Version,
    pub title: String,
    pub notes: String,
    pub published: String,
    pub url: String,
    /// This platform's binary and its signature, if the release has them.
    pub binary: Option<(String, String)>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    published_at: Option<String>,
    html_url: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

/// The release asset name for this build's platform.
pub fn asset_name() -> Option<&'static str> {
    if cfg!(all(windows, target_arch = "x86_64")) {
        Some("freyr-x86_64-pc-windows-msvc.exe")
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("freyr-aarch64-apple-darwin")
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some("freyr-x86_64-apple-darwin")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("freyr-x86_64-unknown-linux-gnu")
    } else {
        None
    }
}

pub(crate) fn agent(redirects: u32) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .https_only(true)
        .http_status_as_error(true)
        .max_redirects(redirects)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(300)))
        .user_agent(concat!("freyr/", env!("CARGO_PKG_VERSION")))
        .build();
    ureq::Agent::new_with_config(config)
}

fn parse_release(r: GhRelease) -> Option<Release> {
    if r.draft || r.prerelease {
        return None;
    }
    let version = Version::parse(&r.tag_name)?;
    let binary = asset_name().and_then(|name| {
        let bin = r.assets.iter().find(|a| a.name == name)?;
        let sig = r.assets.iter().find(|a| a.name == format!("{name}.sig"))?;
        Some((bin.browser_download_url.clone(), sig.browser_download_url.clone()))
    });
    Some(Release {
        version,
        title: r.name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| format!("Freyr {version}")),
        notes: r.body.unwrap_or_default(),
        published: r.published_at.unwrap_or_default().chars().take(10).collect(),
        url: r.html_url,
        binary,
    })
}

/// Recent releases, newest first (the changelog).
pub fn releases() -> Result<Vec<Release>, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases?per_page=20");
    let list: Vec<GhRelease> = agent(0)
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("Couldn't reach GitHub: {e}"))?
        .body_mut()
        .with_config()
        .limit(MAX_JSON)
        .read_json()
        .map_err(|e| format!("Unexpected reply from GitHub: {e}"))?;
    let mut out: Vec<Release> = list.into_iter().filter_map(parse_release).collect();
    out.sort_by(|a, b| b.version.cmp(&a.version));
    Ok(out)
}

/// The newest release if it is newer than this build and installable here.
pub fn newer(releases: &[Release]) -> Option<Release> {
    releases
        .iter()
        .filter(|r| r.version > Version::current() && r.binary.is_some())
        .max_by_key(|r| r.version)
        .cloned()
}

fn download(url: &str, limit: u64, progress: &dyn Fn(f32)) -> Result<Vec<u8>, String> {
    // Release assets redirect to GitHub's object storage (still HTTPS-only).
    let mut resp = agent(5).get(url).call().map_err(|e| format!("Download failed: {e}"))?;
    let total = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|&n| n > 0);
    if total.is_some_and(|n| n > limit) {
        return Err("Download is unexpectedly large".into());
    }
    let mut reader = resp.body_mut().with_config().limit(limit).reader();
    let mut out = Vec::with_capacity(total.unwrap_or(0) as usize);
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("Download failed: {e}"))?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
        if let Some(total) = total {
            progress((out.len() as f32 / total as f32).min(1.0));
        }
    }
    Ok(out)
}

/// Checks `binary` against a raw 64-byte Ed25519 signature.
pub fn verify(binary: &[u8], signature: &[u8], key: &[u8; 32]) -> Result<(), String> {
    let key = VerifyingKey::from_bytes(key).map_err(|_| "Invalid update key".to_string())?;
    let sig: [u8; 64] = signature.try_into().map_err(|_| "Malformed update signature".to_string())?;
    key.verify_strict(binary, &Signature::from_bytes(&sig))
        .map_err(|_| "The update's signature doesn't match: not installed".to_string())
}

/// Downloads, verifies and swaps in the new executable.
pub fn install(release: &Release, staging: &Path, progress: &dyn Fn(f32)) -> Result<(), String> {
    let (bin_url, sig_url) = release.binary.clone().ok_or("No download for this platform")?;
    let signature = download(&sig_url, 1024, &|_| {})?;
    let binary = download(&bin_url, MAX_BINARY, progress)?;
    verify(&binary, &signature, &PUBLIC_KEY)?;

    std::fs::create_dir_all(staging).map_err(|e| e.to_string())?;
    let file = staging.join(if cfg!(windows) { "freyr-update.exe" } else { "freyr-update" });
    std::fs::write(&file, &binary).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    let result = self_replace::self_replace(&file).map_err(|e| format!("Couldn't replace the app: {e}"));
    let _ = std::fs::remove_file(&file);
    result
}

/// Starts the (already replaced) executable and lets the caller quit.
pub fn relaunch(background: bool) -> Result<(), String> {
    let exe: PathBuf = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut cmd = std::process::Command::new(exe);
    cmd.arg(UPDATED_ARG);
    if background {
        cmd.arg(crate::desktop::BACKGROUND_ARG);
    }
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

pub fn was_updated() -> bool {
    std::env::args().any(|a| a == UPDATED_ARG)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn versions() {
        assert_eq!(Version::parse("v0.3.1"), Some(Version(0, 3, 1)));
        assert_eq!(Version::parse("1.2.3-beta"), None);
        assert_eq!(Version::parse("1.2"), None);
        assert!(Version(0, 10, 0) > Version(0, 9, 9));
        assert!(Version::parse(CURRENT).is_some());
    }

    #[test]
    fn signatures() {
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let public = key.verifying_key().to_bytes();
        let data = b"freyr binary";
        let sig = key.sign(data).to_bytes();
        assert!(verify(data, &sig, &public).is_ok());
        assert!(verify(b"tampered", &sig, &public).is_err());
        assert!(verify(data, &sig[..10], &public).is_err());
        assert!(VerifyingKey::from_bytes(&PUBLIC_KEY).is_ok());
    }

    #[test]
    fn picks_newest_installable() {
        let gh = |tag: &str, assets: bool, pre: bool| GhRelease {
            tag_name: tag.into(),
            name: None,
            body: Some("notes".into()),
            draft: false,
            prerelease: pre,
            published_at: Some("2026-12-20T10:00:00Z".into()),
            html_url: "https://github.com/x".into(),
            assets: if assets {
                let name = asset_name().unwrap_or("none");
                vec![
                    GhAsset { name: name.into(), browser_download_url: "https://a/bin".into() },
                    GhAsset { name: format!("{name}.sig"), browser_download_url: "https://a/sig".into() },
                ]
            } else {
                vec![]
            },
        };
        let list: Vec<Release> =
            [gh("v99.0.0", true, true), gh("v98.0.0", false, false), gh("v97.0.0", true, false), gh("v0.0.1", true, false)]
                .into_iter()
                .filter_map(parse_release)
                .collect();
        assert_eq!(list.len(), 3, "pre-releases are skipped");
        let pick = newer(&list).expect("an update");
        assert_eq!(pick.version, Version(97, 0, 0), "needs assets for this platform");
        assert_eq!(list[0].published, "2026-12-20");
    }
}
