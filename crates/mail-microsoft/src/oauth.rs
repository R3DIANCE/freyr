//! Microsoft identity platform (v2.0) OAuth 2.0 for a native public client:
//! authorization code + PKCE (S256) with a loopback redirect (RFC 8252).
//!
//! # App registration (Microsoft Entra admin center)
//!
//! - Platform: **Mobile and desktop applications**, redirect URI
//!   **`http://localhost/callback`**. Microsoft ignores the port when matching
//!   `localhost` redirect URIs, so the random port chosen at runtime matches;
//!   the path is matched, hence `/callback`.
//!   <https://learn.microsoft.com/en-us/entra/identity-platform/reply-url#localhost-exceptions>
//! - Authentication → **Allow public client flows: Yes** (no client secret is
//!   ever used or shipped).
//! - Supported account types: **Accounts in any organizational directory and
//!   personal Microsoft accounts** (required for the `/common` authority).
//! - API permissions (Microsoft Graph, delegated): `offline_access`, `openid`,
//!   `profile`, `email`, `User.Read`, `Mail.ReadWrite`, `Mail.Send`.
//!
//! # Security properties
//! - PKCE verifier (64 random bytes) and CSRF `state` (32 random bytes) per attempt.
//! - The listener binds loopback only (127.0.0.1, plus ::1 on the same port when
//!   available, since browsers may resolve `localhost` to either), on a random
//!   port, accepts only loopback peers and gives up after a timeout.
//! - `state` is compared in constant time; callbacks with a wrong state are rejected.
//! - Tokens are never logged; `Debug` output is redacted.

use std::{
    fmt,
    io::{Read, Write},
    net::{Ipv6Addr, SocketAddr, TcpListener, TcpStream},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use mail_core::{MailError, MailResult as Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::http::{map_error, Http};

pub const AUTHORIZE_URL: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/authorize";
pub const TOKEN_URL: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/token";
pub const SCOPES: &str = "offline_access openid profile email User.Read Mail.ReadWrite Mail.Send";
/// The redirect URI to register (the runtime one adds a random port).
pub const REGISTERED_REDIRECT_URI: &str = "http://localhost/callback";
/// File in the config directory holding just the application (client) id.
pub const CLIENT_ID_FILE: &str = "microsoft_client_id.txt";
const CLIENT_ID_ENV: &str = "FREYR_MS_CLIENT_ID";
/// Tenant id of personal Microsoft accounts (outlook.com, hotmail.com, live.com).
const CONSUMER_TENANT: &str = "9188040d-6c67-4c5b-b112-36a304b66dad";

/// The app's registration: a public client, so there is no secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MsClient {
    pub client_id: String,
}

impl MsClient {
    /// Validates the application (client) id, which must be a GUID.
    pub fn new(client_id: impl AsRef<str>) -> Result<Self> {
        let client_id = client_id.as_ref().trim();
        if !is_guid(client_id) {
            return Err(MailError::Config(
                "the Microsoft client id must be a GUID (Application (client) ID in Entra)".into(),
            ));
        }
        Ok(Self {
            client_id: client_id.to_ascii_lowercase(),
        })
    }

    /// Finds the client id, in order: build-time `FREYR_MS_CLIENT_ID` (release
    /// builds), runtime env `FREYR_MS_CLIENT_ID`, then `microsoft_client_id.txt`
    /// in `config_dir`. `Ok(None)` means Microsoft sign-in is not configured.
    pub fn discover(config_dir: &Path) -> Result<Option<Self>> {
        discover_from(
            option_env!("FREYR_MS_CLIENT_ID"),
            std::env::var(CLIENT_ID_ENV).ok(),
            config_dir,
        )
    }
}

fn discover_from(build: Option<&str>, runtime: Option<String>, dir: &Path) -> Result<Option<MsClient>> {
    if let Some(id) = build.filter(|s| !s.trim().is_empty()) {
        return MsClient::new(id).map(Some);
    }
    if let Some(id) = runtime.filter(|s| !s.trim().is_empty()) {
        return MsClient::new(id).map(Some);
    }
    let path = dir.join(CLIENT_ID_FILE);
    let meta = match std::fs::metadata(&path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(MailError::Config(e.to_string())),
    };
    if meta.len() > 1024 {
        return Err(MailError::Config(format!("{CLIENT_ID_FILE} is too large")));
    }
    let text = std::fs::read_to_string(&path).map_err(|e| MailError::Config(e.to_string()))?;
    MsClient::new(text.trim_start_matches('\u{feff}')).map(Some)
}

/// `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx` (hex).
pub fn is_guid(s: &str) -> bool {
    let groups: Vec<&str> = s.split('-').collect();
    groups.len() == 5
        && groups
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(g, len)| g.len() == len && g.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Tokens returned by the token endpoint.
#[derive(Clone, Deserialize)]
pub struct Tokens {
    pub access_token: String,
    #[serde(default = "default_expiry")]
    pub expires_in: u64,
    /// Present when `offline_access` was granted; may be rotated on refresh.
    pub refresh_token: Option<String>,
    pub id_token: Option<String>,
}

fn default_expiry() -> u64 {
    3600
}

impl fmt::Debug for Tokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Tokens { <redacted> }")
    }
}

impl Tokens {
    /// Whether the signed-in account is a personal Microsoft account, from the
    /// `tid` claim of the ID token. The token came straight from the token
    /// endpoint over TLS and is only used to pick a web UI, so it is not verified.
    pub fn is_consumer(&self) -> Option<bool> {
        let payload = self.id_token.as_deref()?.split('.').nth(1)?;
        let bytes = URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).ok()?;
        let claims: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        Some(claims.get("tid")?.as_str()? == CONSUMER_TENANT)
    }
}

/// An authorization in progress: open `url` in the browser, then call `wait`.
pub struct PendingAuthorization {
    pub url: String,
    listeners: Vec<TcpListener>,
    verifier: String,
    state: String,
    redirect_uri: String,
    client: MsClient,
}

impl fmt::Debug for PendingAuthorization {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PendingAuthorization")
            .field("redirect_uri", &self.redirect_uri)
            .finish_non_exhaustive()
    }
}

pub fn begin(client: &MsClient, login_hint: Option<&str>) -> Result<PendingAuthorization> {
    let v4 = TcpListener::bind(("127.0.0.1", 0))
        .map_err(|e| MailError::Network(format!("cannot open loopback port: {e}")))?;
    let port = v4
        .local_addr()
        .map_err(|e| MailError::Network(e.to_string()))?
        .port();
    let mut listeners = vec![v4];
    // Best effort: browsers may resolve `localhost` to ::1 first.
    if let Ok(v6) = TcpListener::bind(SocketAddr::from((Ipv6Addr::LOCALHOST, port))) {
        listeners.push(v6);
    }
    let redirect_uri = format!("http://localhost:{port}/callback");

    let verifier = random_token(64)?;
    let state = random_token(32)?;
    let url = authorize_url(client, &redirect_uri, &verifier, &state, login_hint)?;
    Ok(PendingAuthorization {
        url,
        listeners,
        verifier,
        state,
        redirect_uri,
        client: client.clone(),
    })
}

fn authorize_url(
    client: &MsClient,
    redirect_uri: &str,
    verifier: &str,
    state: &str,
    login_hint: Option<&str>,
) -> Result<String> {
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let mut params = vec![
        ("client_id", client.client_id.as_str()),
        ("response_type", "code"),
        ("redirect_uri", redirect_uri),
        ("response_mode", "query"),
        ("scope", SCOPES),
        ("code_challenge", challenge.as_str()),
        ("code_challenge_method", "S256"),
        ("state", state),
        ("prompt", "select_account"),
    ];
    let hint = login_hint.map(str::trim).filter(|h| mail_core::is_valid_address(h));
    if let Some(hint) = hint {
        params.push(("login_hint", hint));
    }
    url::Url::parse_with_params(AUTHORIZE_URL, &params)
        .map(|u| u.to_string())
        .map_err(|e| MailError::Config(e.to_string()))
}

impl PendingAuthorization {
    /// Blocks until the browser redirects back, the timeout passes, or `cancel` is set.
    pub fn wait(self, timeout: Duration, cancel: &AtomicBool) -> Result<Tokens> {
        for l in &self.listeners {
            l.set_nonblocking(true)
                .map_err(|e| MailError::Network(e.to_string()))?;
        }
        let deadline = Instant::now() + timeout;

        while Instant::now() < deadline {
            if cancel.load(Ordering::Relaxed) {
                return Err(MailError::Cancelled);
            }
            let mut accepted = None;
            for l in &self.listeners {
                match l.accept() {
                    Ok((stream, addr)) if addr.ip().is_loopback() => {
                        accepted = Some(stream);
                        break;
                    }
                    Ok(_) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(e) => return Err(MailError::Network(e.to_string())),
                }
            }
            let Some(stream) = accepted else {
                thread::sleep(Duration::from_millis(100));
                continue;
            };
            if let Some(code) = self.handle(stream)? {
                return exchange_code(&self.client, &code, &self.verifier, &self.redirect_uri);
            }
        }
        Err(MailError::Cancelled)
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
            respond(
                &mut stream,
                "400 Bad Request",
                "This sign-in link is not valid. Return to the app and try again.",
            );
            return Ok(None);
        }
        if let Some(error) = error {
            respond(&mut stream, "200 OK", "Sign-in was cancelled. You can close this tab.");
            let error: String = error
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                .take(64)
                .collect();
            return Err(if error == "access_denied" {
                MailError::Cancelled
            } else {
                MailError::Auth(error)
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

fn exchange_code(client: &MsClient, code: &str, verifier: &str, redirect_uri: &str) -> Result<Tokens> {
    let http = Http::new();
    let resp = http.with_retry(|agent| {
        agent.post(TOKEN_URL).send_form([
            ("client_id", client.client_id.as_str()),
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect_uri),
            ("code_verifier", verifier),
            ("scope", SCOPES),
        ])
    })?;
    token_response(resp)
}

/// Gets a fresh access token. The response may carry a rotated refresh token,
/// which replaces the old one. `Auth` errors mean the user must sign in again.
pub(crate) fn refresh(http: &Http, client: &MsClient, refresh_token: &str) -> Result<Tokens> {
    let resp = http.with_retry(|agent| {
        agent.post(TOKEN_URL).send_form([
            ("client_id", client.client_id.as_str()),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("scope", SCOPES),
        ])
    })?;
    token_response(resp)
}

fn token_response(mut resp: ureq::http::Response<ureq::Body>) -> Result<Tokens> {
    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .with_config()
        .limit(256 * 1024)
        .read_to_string()
        .map_err(|e| MailError::Network(e.to_string()))?;
    if (200..300).contains(&status) {
        let tokens: Tokens = serde_json::from_str(&text)
            .map_err(|_| MailError::Parse("token response is not valid".into()))?;
        if tokens.access_token.is_empty() {
            return Err(MailError::Parse("token response has no access token".into()));
        }
        return Ok(tokens);
    }
    // invalid_grant / interaction_required (revoked, expired, MFA or consent
    // changes) come back as 400 and map to Auth.
    Err(map_error(status, &serde_json::from_str(&text).unwrap_or_default()))
}

fn random_token(bytes: usize) -> Result<String> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).map_err(|e| MailError::Config(format!("no secure randomness: {e}")))?;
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
    use std::collections::HashMap;

    const ID: &str = "0b5f2c3e-1a2b-4c3d-8e9f-0123456789ab";

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let mut buf = [0u8; 8];
        getrandom::fill(&mut buf).unwrap();
        let dir = std::env::temp_dir().join(format!("freyr-ms-{name}-{}", URL_SAFE_NO_PAD.encode(buf)));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn validates_client_id() {
        assert!(MsClient::new(ID).is_ok());
        assert_eq!(MsClient::new(format!("  {}\n", ID.to_uppercase())).unwrap().client_id, ID);
        assert!(MsClient::new("").is_err());
        assert!(MsClient::new("0b5f2c3e1a2b4c3d8e9f0123456789ab").is_err());
        assert!(MsClient::new("0b5f2c3e-1a2b-4c3d-8e9f-0123456789ag").is_err());
        assert!(MsClient::new("123-abc.apps.googleusercontent.com").is_err());
        assert!(MsClient::new(format!("{ID}&x=1")).is_err());
    }

    #[test]
    fn discovery_order() {
        let dir = temp_dir("discover");
        let other = "11111111-2222-3333-4444-555555555555";
        let third = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";
        assert_eq!(discover_from(None, None, &dir).unwrap(), None);

        std::fs::write(dir.join(CLIENT_ID_FILE), format!("\u{feff}{third}\r\n")).unwrap();
        assert_eq!(discover_from(None, None, &dir).unwrap().unwrap().client_id, third);
        // Runtime env beats the file, build-time beats both; blank values are ignored.
        assert_eq!(discover_from(None, Some(other.into()), &dir).unwrap().unwrap().client_id, other);
        assert_eq!(discover_from(Some(ID), Some(other.into()), &dir).unwrap().unwrap().client_id, ID);
        assert_eq!(discover_from(Some(" "), Some("".into()), &dir).unwrap().unwrap().client_id, third);
        // An invalid configured value is an error, not a silent fallback.
        assert!(discover_from(None, Some("nope".into()), &dir).is_err());
        std::fs::write(dir.join(CLIENT_ID_FILE), "not a guid").unwrap();
        assert!(discover_from(None, None, &dir).is_err());
        std::fs::write(dir.join(CLIENT_ID_FILE), "x".repeat(4096)).unwrap();
        assert!(discover_from(None, None, &dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn authorize_url_parameters() {
        let client = MsClient::new(ID).unwrap();
        let p = begin(&client, Some("ana@outlook.com")).unwrap();
        let url = url::Url::parse(&p.url).unwrap();
        assert_eq!(url.scheme(), "https");
        assert_eq!(url.host_str(), Some("login.microsoftonline.com"));
        assert_eq!(url.path(), "/common/oauth2/v2.0/authorize");
        let q: HashMap<String, String> = url.query_pairs().into_owned().collect();
        assert_eq!(q["client_id"], ID);
        assert_eq!(q["response_type"], "code");
        assert_eq!(q["scope"], SCOPES);
        assert_eq!(q["prompt"], "select_account");
        assert_eq!(q["code_challenge_method"], "S256");
        assert_eq!(q["login_hint"], "ana@outlook.com");
        assert_eq!(q["state"], p.state);
        assert!(q["redirect_uri"].starts_with("http://localhost:"));
        assert!(q["redirect_uri"].ends_with("/callback"));
        assert_eq!(q["redirect_uri"], p.redirect_uri);
        // challenge = BASE64URL(SHA256(verifier)), verifier never leaves the app.
        let expected = URL_SAFE_NO_PAD.encode(Sha256::digest(p.verifier.as_bytes()));
        assert_eq!(q["code_challenge"], expected);
        assert!(!p.url.contains(&p.verifier));
        assert!(!p.url.contains("client_secret"));
        assert!(p.verifier.len() >= 43 && p.verifier.len() <= 128);
        // Fresh randomness per attempt.
        let p2 = begin(&client, None).unwrap();
        assert_ne!(p.state, p2.state);
        assert!(!p2.url.contains("login_hint"));
        // Hints that are not addresses are dropped.
        let p3 = begin(&client, Some("x&prompt=none")).unwrap();
        assert!(!p3.url.contains("login_hint"));
    }

    #[test]
    fn detects_consumer_accounts() {
        let jwt = |claims: &str| format!("e30.{}.sig", URL_SAFE_NO_PAD.encode(claims));
        let tokens = |id: Option<String>| Tokens {
            access_token: "a".into(),
            expires_in: 3600,
            refresh_token: None,
            id_token: id,
        };
        assert_eq!(tokens(Some(jwt(&format!(r#"{{"tid":"{CONSUMER_TENANT}"}}"#)))).is_consumer(), Some(true));
        assert_eq!(tokens(Some(jwt(&format!(r#"{{"tid":"{ID}"}}"#)))).is_consumer(), Some(false));
        assert_eq!(tokens(None).is_consumer(), None);
        assert_eq!(format!("{:?}", tokens(None)), "Tokens { <redacted> }");
    }

    #[test]
    fn ct_eq() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"ab"));
    }
}
