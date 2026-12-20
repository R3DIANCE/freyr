//! Minimal blocking HTTPS layer on `ureq` + rustls (no async runtime).
//! HTTPS only, no redirects, bounded timeouts, retry with exponential backoff
//! that honours Graph throttling (`429`/`503` + `Retry-After`).

use std::{thread, time::Duration};

use mail_core::{MailError, MailResult as Result};
use serde::de::DeserializeOwned;
use ureq::{http::Response, Body};

/// Largest raw message (`/$value`) we will buffer.
pub(crate) const MAX_RAW: u64 = 64 * 1024 * 1024;
/// Largest JSON document we will buffer (lists, batches, delta pages).
const MAX_JSON: u64 = 16 * 1024 * 1024;
/// Largest error body we read.
const MAX_ERROR: u64 = 64 * 1024;
pub(crate) const MAX_ATTEMPTS: u32 = 4;
/// Never sleep longer than this for one `Retry-After`.
pub(crate) const MAX_RETRY_WAIT: Duration = Duration::from_secs(30);

#[derive(Clone)]
pub(crate) struct Http {
    pub(crate) agent: ureq::Agent,
}

impl Http {
    pub(crate) fn new() -> Self {
        let config = ureq::Agent::config_builder()
            .https_only(true)
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_global(Some(Duration::from_secs(120)))
            .user_agent(concat!("freyr/", env!("CARGO_PKG_VERSION")))
            .build();
        Self {
            agent: ureq::Agent::new_with_config(config),
        }
    }

    /// Runs `send` with retries on transient failures (network errors, 429, 5xx),
    /// honouring `Retry-After`. Returns the final response, successful or not.
    pub(crate) fn with_retry(
        &self,
        send: impl Fn(&ureq::Agent) -> std::result::Result<Response<Body>, ureq::Error>,
    ) -> Result<Response<Body>> {
        let mut attempt = 0;
        loop {
            attempt += 1;
            match send(&self.agent) {
                Ok(resp) => {
                    let status = resp.status().as_u16();
                    if is_retryable_status(status) && attempt < MAX_ATTEMPTS {
                        let wait = retry_after(&resp).unwrap_or_else(|| backoff(attempt));
                        log::debug!("HTTP {status}, retrying in {wait:?}");
                        thread::sleep(wait);
                        continue;
                    }
                    return Ok(resp);
                }
                Err(err) => {
                    if attempt < MAX_ATTEMPTS && is_transient(&err) {
                        log::debug!("network error ({err}), retrying");
                        thread::sleep(backoff(attempt));
                        continue;
                    }
                    return Err(MailError::Network(err.to_string()));
                }
            }
        }
    }
}

pub(crate) fn is_retryable_status(status: u16) -> bool {
    matches!(status, 429 | 500 | 502 | 503 | 504)
}

/// Reads a JSON body from a successful response, or maps an error response.
pub(crate) fn read_json<T: DeserializeOwned>(mut resp: Response<Body>) -> Result<T> {
    let status = resp.status().as_u16();
    if (200..300).contains(&status) {
        return resp
            .body_mut()
            .with_config()
            .limit(MAX_JSON)
            .read_json::<T>()
            .map_err(|e| MailError::Parse(e.to_string()));
    }
    Err(error_from(status, &mut resp))
}

/// Reads a raw body (bounded by `limit`) from a successful response.
pub(crate) fn read_bytes(mut resp: Response<Body>, limit: u64) -> Result<Vec<u8>> {
    let status = resp.status().as_u16();
    if (200..300).contains(&status) {
        return resp
            .body_mut()
            .with_config()
            .limit(limit)
            .read_to_vec()
            .map_err(|e| MailError::Network(e.to_string()));
    }
    Err(error_from(status, &mut resp))
}

/// Checks a response with no interesting body.
pub(crate) fn expect_ok(mut resp: Response<Body>) -> Result<()> {
    let status = resp.status().as_u16();
    if (200..300).contains(&status) {
        Ok(())
    } else {
        Err(error_from(status, &mut resp))
    }
}

fn error_from(status: u16, resp: &mut Response<Body>) -> MailError {
    let text = resp
        .body_mut()
        .with_config()
        .limit(MAX_ERROR)
        .read_to_string()
        .unwrap_or_default();
    map_error(status, &serde_json::from_str(&text).unwrap_or_default())
}

/// Maps a Graph error (`{"error":{"code","message"}}`) or an identity-platform
/// error (`{"error":"invalid_grant","error_description":...}`) to `MailError`.
/// Messages are truncated and never contain request data such as tokens.
pub(crate) fn map_error(status: u16, body: &serde_json::Value) -> MailError {
    let err = body.get("error");
    let code = err
        .and_then(|e| e.get("code").and_then(|c| c.as_str()).or_else(|| e.as_str()))
        .unwrap_or("");
    let message = err
        .and_then(|e| e.get("message"))
        .and_then(|m| m.as_str())
        .or_else(|| body.get("error_description").and_then(|d| d.as_str()))
        .filter(|m| !m.is_empty())
        .map(|m| {
            let m: String = m.chars().filter(|c| !c.is_control()).take(300).collect();
            if code.is_empty() {
                m
            } else {
                format!("{code}: {m}")
            }
        })
        .unwrap_or_else(|| {
            if code.is_empty() {
                format!("HTTP {status}")
            } else {
                code.to_string()
            }
        });
    if code.eq_ignore_ascii_case("syncStateNotFound")
        || code.eq_ignore_ascii_case("syncStateInvalid")
        || code.eq_ignore_ascii_case("resyncRequired")
    {
        return MailError::SyncExpired;
    }
    if matches!(
        code,
        "invalid_grant" | "interaction_required" | "consent_required" | "login_required"
    ) {
        return MailError::Auth(message);
    }
    match status {
        401 => MailError::Auth(message),
        404 => MailError::NotFound,
        410 => MailError::SyncExpired,
        _ => MailError::Server { status, message },
    }
}

fn is_transient(err: &ureq::Error) -> bool {
    matches!(
        err,
        ureq::Error::Io(_) | ureq::Error::Timeout(_) | ureq::Error::ConnectionFailed
    )
}

pub(crate) fn backoff(attempt: u32) -> Duration {
    Duration::from_millis(500 * 2u64.pow(attempt.saturating_sub(1).min(6)))
}

fn retry_after(resp: &Response<Body>) -> Option<Duration> {
    parse_retry_after(resp.headers().get("retry-after")?.to_str().ok()?)
}

/// `Retry-After` in seconds (Graph never sends the HTTP-date form), capped.
pub(crate) fn parse_retry_after(value: &str) -> Option<Duration> {
    let secs: u64 = value.trim().parse().ok()?;
    Some(Duration::from_secs(secs).min(MAX_RETRY_WAIT))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn maps_graph_errors() {
        let e = map_error(401, &json!({"error":{"code":"InvalidAuthenticationToken","message":"expired"}}));
        assert!(matches!(e, MailError::Auth(ref m) if m.contains("expired")));
        let e = map_error(404, &json!({"error":{"code":"ErrorItemNotFound","message":"x"}}));
        assert!(matches!(e, MailError::NotFound));
        assert!(matches!(map_error(410, &json!({})), MailError::SyncExpired));
        let e = map_error(400, &json!({"error":{"code":"SyncStateNotFound","message":"gone"}}));
        assert!(matches!(e, MailError::SyncExpired));
        let e = map_error(429, &json!({"error":{"code":"ApplicationThrottled","message":"slow down"}}));
        assert!(matches!(e, MailError::Server { status: 429, ref message } if message.contains("slow down")));
        assert!(e.is_transient());
        let e = map_error(500, &serde_json::Value::Null);
        assert!(matches!(e, MailError::Server { status: 500, ref message } if message == "HTTP 500"));
    }

    #[test]
    fn maps_token_endpoint_errors() {
        let e = map_error(400, &json!({"error":"invalid_grant","error_description":"AADSTS70008: expired"}));
        assert!(matches!(e, MailError::Auth(ref m) if m.contains("AADSTS70008")));
        let e = map_error(400, &json!({"error":"interaction_required","error_description":"MFA"}));
        assert!(e.needs_reauth());
        let e = map_error(400, &json!({"error":"invalid_scope","error_description":"bad"}));
        assert!(matches!(e, MailError::Server { status: 400, .. }));
    }

    #[test]
    fn retry_after_is_capped() {
        assert_eq!(parse_retry_after("5"), Some(Duration::from_secs(5)));
        assert_eq!(parse_retry_after("3600"), Some(MAX_RETRY_WAIT));
        assert_eq!(parse_retry_after("Wed, 21 Oct 2015 07:28:00 GMT"), None);
        assert!(is_retryable_status(429) && is_retryable_status(503) && !is_retryable_status(404));
    }
}
