//! Google OAuth 2.0 for installed apps: authorization code + PKCE (S256)
//! with a loopback redirect on 127.0.0.1 (RFC 8252).
//!
//! Security properties:
//! - PKCE verifier (64 random bytes) and CSRF `state` (32 random bytes) per attempt.
//! - The listener binds 127.0.0.1 only, on a random port, and gives up after a timeout.
//! - `state` is compared in constant time; callbacks with a wrong state are rejected.
//! - Only the minimal Gmail scope is requested (`gmail.modify`: no permanent deletion).
//! - Secrets are never logged; `Debug` output is redacted.

use std::{
    fmt,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::{
    error::{GmailError, Result},
    http::{expect_ok, read_json, Http},
};

pub const SCOPE: &str = "https://www.googleapis.com/auth/gmail.modify";
const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const REVOKE_URL: &str = "https://oauth2.googleapis.com/revoke";

/// The app's OAuth client ("Desktop app" type in Google Cloud Console).
/// For installed apps Google treats the secret as non-confidential, but we
/// still keep it out of logs and source control.
#[derive(Clone)]
pub struct OAuthClient {
    pub client_id: String,
    client_secret: String,
    /// Compiled into this build (release builds), rather than the user's own.
    bundled: bool,
}

impl fmt::Debug for OAuthClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OAuthClient")
            .field("client_id", &self.client_id)
            .field("client_secret", &"<redacted>")
            .finish()
    }
}

impl OAuthClient {
    pub fn new(client_id: impl Into<String>, client_secret: impl Into<String>) -> Result<Self> {
        let client_id = client_id.into().trim().to_string();
        let client_secret = client_secret.into().trim().to_string();
        if !client_id.ends_with(".apps.googleusercontent.com") {
            return Err(GmailError::Config(
                "client_id does not look like a Google OAuth client id".into(),
            ));
        }
        if client_secret.is_empty() {
            return Err(GmailError::Config("client_secret is empty".into()));
        }
        Ok(Self {
            client_id,
            client_secret,
            bundled: false,
        })
    }

    /// The client compiled into this build, if any. Official releases ship
    /// one, so Google sign-in needs no setup; source builds bring their own.
    pub fn bundled() -> Result<Option<Self>> {
        match (non_empty(option_env!("FREYR_CLIENT_ID")), non_empty(option_env!("FREYR_CLIENT_SECRET"))) {
            (Some(id), Some(secret)) => Self::new(id, secret).map(|c| Some(Self { bundled: true, ..c })),
            _ => Ok(None),
        }
    }

    /// Whether this is the client compiled into the build (not the user's own).
    pub fn is_bundled(&self) -> bool {
        self.bundled
    }

    /// Parses the JSON file downloaded from Google Cloud Console
    /// (`{"installed": {"client_id": ..., "client_secret": ...}}`).
    pub fn from_google_json(json: &str) -> Result<Self> {
        #[derive(Deserialize)]
        struct File {
            installed: Option<Inner>,
        }
        #[derive(Deserialize)]
        struct Inner {
            client_id: String,
            client_secret: String,
        }
        let file: File =
            serde_json::from_str(json).map_err(|e| GmailError::Config(e.to_string()))?;
        let inner = file.installed.ok_or_else(|| {
            GmailError::Config("expected an \"installed\" (Desktop app) OAuth client".into())
        })?;
        Self::new(inner.client_id, inner.client_secret)
    }

    /// Finds credentials, in order: build-time env (`FREYR_CLIENT_ID` /
    /// `FREYR_CLIENT_SECRET`, for release builds), runtime env, then
    /// `client_secret*.json` in the config directory.
    pub fn discover(config_dir: &Path) -> Result<Option<Self>> {
        if let Some(client) = Self::bundled()? {
            return Ok(Some(client));
        }
        let id = std::env::var("FREYR_CLIENT_ID").ok();
        let secret = std::env::var("FREYR_CLIENT_SECRET").ok();
        if let (Some(id), Some(secret)) = (non_empty(id.as_deref()), non_empty(secret.as_deref())) {
            return Self::new(id, secret).map(Some);
        }
        let Ok(entries) = std::fs::read_dir(config_dir) else {
            return Ok(None);
        };
        let mut files: Vec<_> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("client_secret") && n.ends_with(".json"))
            })
            .collect();
        files.sort();
        match files.first() {
            Some(path) => {
                let meta = std::fs::metadata(path).map_err(|e| GmailError::Config(e.to_string()))?;
                if meta.len() > 64 * 1024 {
                    return Err(GmailError::Config("client secret file is too large".into()));
                }
                let json =
                    std::fs::read_to_string(path).map_err(|e| GmailError::Config(e.to_string()))?;
                Self::from_google_json(&json).map(Some)
            }
            None => Ok(None),
        }
    }
}

/// CI passes an unset secret as an empty string: treat it as absent.
fn non_empty(v: Option<&str>) -> Option<&str> {
    v.map(str::trim).filter(|v| !v.is_empty())
}

/// Tokens returned by Google. `refresh_token` is only present on first consent.
#[derive(Deserialize)]
pub struct Tokens {
    pub access_token: String,
    #[serde(default = "default_expiry")]
    pub expires_in: u64,
    pub refresh_token: Option<String>,
}

fn default_expiry() -> u64 {
    3600
}

impl fmt::Debug for Tokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Tokens { <redacted> }")
    }
}

/// An authorization in progress: open `url` in the browser, then call `wait`.
pub struct PendingAuthorization {
    pub url: String,
    listener: TcpListener,
    verifier: String,
    state: String,
    redirect_uri: String,
    client: OAuthClient,
}

pub fn begin(client: &OAuthClient, login_hint: Option<&str>) -> Result<PendingAuthorization> {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .map_err(|e| GmailError::Network(format!("cannot open loopback port: {e}")))?;
    let port = listener
        .local_addr()
        .map_err(|e| GmailError::Network(e.to_string()))?
        .port();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");

    let verifier = random_token(64)?;
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let state = random_token(32)?;

    let mut params = vec![
        ("client_id", client.client_id.as_str()),
        ("redirect_uri", redirect_uri.as_str()),
        ("response_type", "code"),
        ("scope", SCOPE),
        ("code_challenge", challenge.as_str()),
        ("code_challenge_method", "S256"),
        ("state", state.as_str()),
        ("access_type", "offline"),
        // `consent` makes Google return a refresh token even when this
        // account approved Freyr before. The account chooser is skipped when
        // we already know which account is signing in (Sign in again).
        ("prompt", if login_hint.is_some() { "consent" } else { "consent select_account" }),
    ];
    if let Some(hint) = login_hint {
        params.push(("login_hint", hint));
    }
    let url = url::Url::parse_with_params(AUTH_URL, &params)
        .map_err(|e| GmailError::Config(e.to_string()))?
        .to_string();

    Ok(PendingAuthorization {
        url,
        listener,
        verifier,
        state,
        redirect_uri,
        client: client.clone(),
    })
}

impl PendingAuthorization {
    /// Blocks until the browser redirects back, the timeout passes, or `cancel` is set.
    pub fn wait(self, timeout: Duration, cancel: &AtomicBool) -> Result<Tokens> {
        self.listener
            .set_nonblocking(true)
            .map_err(|e| GmailError::Network(e.to_string()))?;
        let deadline = Instant::now() + timeout;

        while Instant::now() < deadline {
            if cancel.load(Ordering::Relaxed) {
                return Err(GmailError::Cancelled);
            }
            let stream = match self.listener.accept() {
                Ok((stream, addr)) if addr.ip().is_loopback() => stream,
                Ok(_) => continue,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(100));
                    continue;
                }
                Err(e) => return Err(GmailError::Network(e.to_string())),
            };
            match self.handle(stream)? {
                Some(code) => return exchange_code(&self.client, &code, &self.verifier, &self.redirect_uri),
                None => continue,
            }
        }
        Err(GmailError::Cancelled)
    }

    /// Returns `Some(code)` for a valid callback, `None` for unrelated requests.
    fn handle(&self, mut stream: TcpStream) -> Result<Option<String>> {
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut buf = [0u8; 8192];
        let mut len = 0;
        while len < buf.len() {
            match stream.read(&mut buf[len..]) {
                Ok(0) => break,
                Ok(n) => {
                    len += n;
                    if buf[..len].windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        let request = String::from_utf8_lossy(&buf[..len]);
        let target = request
            .lines()
            .next()
            .and_then(|line| {
                let mut parts = line.split_whitespace();
                (parts.next() == Some("GET")).then(|| parts.next()).flatten()
            })
            .unwrap_or("");
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        if path != "/callback" {
            respond(&mut stream, "404 Not Found", "Not found.");
            return Ok(None);
        }

        let mut code = None;
        let mut state = None;
        let mut error = None;
        for (k, v) in url::form_urlencoded::parse(query.as_bytes()) {
            match k.as_ref() {
                "code" => code = Some(v.into_owned()),
                "state" => state = Some(v.into_owned()),
                "error" => error = Some(v.into_owned()),
                _ => {}
            }
        }

        if !state.is_some_and(|s| constant_time_eq(s.as_bytes(), self.state.as_bytes())) {
            respond(&mut stream, "400 Bad Request", "This sign-in link is not valid. Return to the app and try again.");
            return Ok(None);
        }
        if let Some(error) = error {
            respond(&mut stream, "200 OK", "Sign-in was cancelled. You can close this tab.");
            return Err(if error == "access_denied" {
                GmailError::Cancelled
            } else {
                GmailError::Auth(error)
            });
        }
        match code {
            Some(code) => {
                respond(&mut stream, "200 OK", "Signed in. You can close this tab and return to Freyr.");
                Ok(Some(code))
            }
            None => {
                respond(&mut stream, "400 Bad Request", "Missing authorization code.");
                Ok(None)
            }
        }
    }
}

fn respond(stream: &mut TcpStream, status: &str, message: &str) {
    let body = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Freyr</title></head>\
         <body style=\"font:15px system-ui;background:#131519;color:#dee0e2;display:grid;place-items:center;height:100vh;margin:0\">\
         <p>{message}</p></body></html>"
    );
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\n\
         Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
         Cache-Control: no-store\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn exchange_code(
    client: &OAuthClient,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
) -> Result<Tokens> {
    let http = Http::new();
    let resp = http.with_retry(|agent| {
        agent.post(TOKEN_URL).send_form([
            ("code", code),
            ("client_id", client.client_id.as_str()),
            ("client_secret", client.client_secret.as_str()),
            ("redirect_uri", redirect_uri),
            ("grant_type", "authorization_code"),
            ("code_verifier", verifier),
        ])
    })?;
    token_response(resp)
}

/// Gets a fresh access token. `Auth` errors mean the user must sign in again.
pub(crate) fn refresh(http: &Http, client: &OAuthClient, refresh_token: &str) -> Result<Tokens> {
    let resp = http.with_retry(|agent| {
        agent.post(TOKEN_URL).send_form([
            ("refresh_token", refresh_token),
            ("client_id", client.client_id.as_str()),
            ("client_secret", client.client_secret.as_str()),
            ("grant_type", "refresh_token"),
        ])
    })?;
    token_response(resp)
}

fn token_response(resp: ureq::http::Response<ureq::Body>) -> Result<Tokens> {
    match read_json::<Tokens>(resp) {
        // invalid_grant (revoked / expired refresh token) comes back as 400.
        Err(GmailError::Api { status: 400, message }) => Err(GmailError::Auth(message)),
        other => other,
    }
}

/// Revokes a token at Google (used when removing an account).
pub fn revoke(token: &str) -> Result<()> {
    let http = Http::new();
    let resp = http.with_retry(|agent| agent.post(REVOKE_URL).send_form([("token", token)]))?;
    expect_ok(resp)
}

fn random_token(bytes: usize) -> Result<String> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).map_err(|e| GmailError::Config(format!("no secure randomness: {e}")))?;
    Ok(URL_SAFE_NO_PAD.encode(buf))
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_google_client_file() {
        let json = r#"{"installed":{"client_id":"123-abc.apps.googleusercontent.com","client_secret":"s3cr3t","redirect_uris":["http://localhost"]}}"#;
        let c = OAuthClient::from_google_json(json).unwrap();
        assert_eq!(c.client_id, "123-abc.apps.googleusercontent.com");
        assert!(!format!("{c:?}").contains("s3cr3t"));
    }

    #[test]
    fn rejects_web_clients() {
        assert!(OAuthClient::from_google_json(r#"{"web":{"client_id":"x","client_secret":"y"}}"#).is_err());
    }

    #[test]
    fn auth_url_has_pkce_and_state() {
        let c = OAuthClient::new("1-a.apps.googleusercontent.com", "s").unwrap();
        let p = begin(&c, None).unwrap();
        assert!(p.url.contains("code_challenge_method=S256"));
        assert!(p.url.contains("state="));
        assert!(p.url.contains("127.0.0.1"));
        assert!(!p.url.contains("client_secret"));
    }

    #[test]
    fn known_account_skips_the_chooser() {
        let c = OAuthClient::new("1-a.apps.googleusercontent.com", "s").unwrap();
        assert!(begin(&c, None).unwrap().url.contains("prompt=consent+select_account"));
        let again = begin(&c, Some("me@gmail.com")).unwrap().url;
        assert!(again.contains("prompt=consent&") || again.ends_with("prompt=consent"));
        assert!(again.contains("login_hint=me%40gmail.com"));
        assert!(!c.is_bundled());
    }

    #[test]
    fn empty_values_are_absent() {
        assert_eq!(non_empty(Some("  ")), None);
        assert_eq!(non_empty(Some(" x ")), Some("x"));
        assert_eq!(non_empty(None), None);
    }

    #[test]
    fn ct_eq() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"ab"));
    }
}
