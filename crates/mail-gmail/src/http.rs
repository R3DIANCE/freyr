//! Minimal blocking HTTPS layer on `ureq` + rustls (no async runtime).
//! HTTPS only, no redirects, bounded timeouts, retry with exponential backoff.

use std::{thread, time::Duration};

use serde::de::DeserializeOwned;
use ureq::{http::Response, Body};

use crate::error::{GmailError, Result};

/// Largest response we will buffer (raw messages with attachments can be big).
const MAX_BODY: u64 = 64 * 1024 * 1024;
const MAX_ATTEMPTS: u32 = 4;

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
            .timeout_global(Some(Duration::from_secs(90)))
            .user_agent(concat!("freyr/", env!("CARGO_PKG_VERSION")))
            .build();
        Self {
            agent: ureq::Agent::new_with_config(config),
        }
    }

    /// Runs `send` with retries on transient failures (network errors, 429, 5xx),
    /// honoring `Retry-After`. Returns the final response, successful or not.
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
                    let retryable = status == 429 || matches!(status, 500 | 502 | 503 | 504);
                    if retryable && attempt < MAX_ATTEMPTS {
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
                    return Err(GmailError::Network(err.to_string()));
                }
            }
        }
    }
}

/// Reads a JSON body from a successful response, or maps an error response.
pub(crate) fn read_json<T: DeserializeOwned>(mut resp: Response<Body>) -> Result<T> {
    let status = resp.status().as_u16();
    if (200..300).contains(&status) {
        return resp
            .body_mut()
            .with_config()
            .limit(MAX_BODY)
            .read_json::<T>()
            .map_err(|e| GmailError::Parse(e.to_string()));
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

pub(crate) fn error_from(status: u16, resp: &mut Response<Body>) -> GmailError {
    // Google errors look like {"error": {"message": "..."}} or {"error": "invalid_grant", ...}.
    let text = resp
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_to_string()
        .unwrap_or_default();
    let message = serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|v| {
            let err = v.get("error")?;
            err.get("message")
                .and_then(|m| m.as_str())
                .or_else(|| v.get("error_description").and_then(|d| d.as_str()))
                .or_else(|| err.as_str())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| format!("HTTP {status}"));
    match status {
        401 => GmailError::Auth(message),
        404 => GmailError::NotFound,
        _ => GmailError::Api { status, message },
    }
}

fn is_transient(err: &ureq::Error) -> bool {
    matches!(
        err,
        ureq::Error::Io(_) | ureq::Error::Timeout(_) | ureq::Error::ConnectionFailed
    )
}

fn backoff(attempt: u32) -> Duration {
    Duration::from_millis(500 * 2u64.pow(attempt.saturating_sub(1)))
}

fn retry_after(resp: &Response<Body>) -> Option<Duration> {
    let secs: u64 = resp.headers().get("retry-after")?.to_str().ok()?.trim().parse().ok()?;
    Some(Duration::from_secs(secs.min(30)))
}
