//! Gmail backend: OAuth 2.0 (PKCE, loopback) and the Gmail REST API.
//!
//! All I/O is blocking and must run off the UI thread.

mod client;
mod error;
mod http;
mod backend;
pub mod oauth;

pub use client::{DraftRef, GmailClient, HistoryDelta, MessagePage, Profile};
pub use error::{GmailError, Result};
pub use oauth::{OAuthClient, PendingAuthorization, Tokens};
