//! Outlook.com / Hotmail / Microsoft 365 backend: Microsoft Graph with OAuth 2.0
//! (PKCE, loopback). See [`oauth`] for the Entra app registration it needs.
//!
//! All I/O is blocking and must run off the UI thread.

mod backend;
mod graph;
mod http;
pub mod oauth;

pub use backend::{MicrosoftBackend, OnRotate};
pub use oauth::{is_guid, MsClient, PendingAuthorization, Tokens, CLIENT_ID_FILE};
