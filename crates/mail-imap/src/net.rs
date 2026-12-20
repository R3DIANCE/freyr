//! Sockets and TLS for IMAP and SMTP.
//!
//! - TLS is rustls with the platform's trust store plus the Mozilla roots
//!   (`webpki-roots`), and host names are always verified.
//! - `Security::StartTls` upgrades or fails; there is no plaintext fallback.
//! - Connect, read and write time out after [`TIMEOUT`].
//! - Every IMAP response is read through [`CappedStream`], which refuses to
//!   buffer more than a per-command budget.
//!
//! **Loopback exception.** Proton Mail Bridge serves IMAP/SMTP on 127.0.0.1
//! with a self-signed certificate generated on the user's machine. When, and
//! only when, the configured host is a loopback IP literal (127.0.0.0/8 or
//! `::1`), the certificate chain is not checked (handshake signatures still
//! are). Loopback traffic never leaves the machine, so there is no network
//! attacker to defend against; a host *name* such as `localhost` does not
//! qualify, because name resolution could point elsewhere.

use std::{
    io::{self, Read, Write},
    net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, OnceLock,
    },
    time::Duration,
};

use lettre::transport::smtp::{
    authentication::Credentials,
    client::{CertificateStore, Tls, TlsParameters},
    SmtpTransport,
};
use mail_core::{Endpoint, MailError, MailResult, Security};
use rustls::{
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    crypto::{verify_tls12_signature, verify_tls13_signature, CryptoProvider},
    pki_types::{CertificateDer, ServerName, UnixTime},
    ClientConfig, ClientConnection, DigitallySignedStruct, RootCertStore, SignatureScheme,
    StreamOwned,
};

use crate::query::{validate_host, validate_port};

pub const TIMEOUT: Duration = Duration::from_secs(30);
/// Longest line accepted before STARTTLS (greeting and tagged reply).
const MAX_PLAIN_LINE: usize = 8 * 1024;

/// Whether `host` is a loopback IP literal (see the module docs).
pub fn is_loopback(host: &str) -> bool {
    host.trim_start_matches('[')
        .trim_end_matches(']')
        .parse::<IpAddr>()
        .is_ok_and(|ip| ip.is_loopback())
}

/// The crypto provider, chosen explicitly so it does not matter which rustls
/// providers other crates in the binary enable. `ring` avoids building
/// aws-lc's C/assembly sources; rustls 0.23.4x deprecates its constructor
/// only because ring lacks post-quantum key exchange.
#[allow(deprecated)]
fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn root_store() -> RootCertStore {
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let native = rustls_native_certs::load_native_certs();
    let (added, _ignored) = roots.add_parsable_certificates(native.certs);
    log::debug!("TLS roots: {} webpki + {added} native", webpki_roots::TLS_SERVER_ROOTS.len());
    roots
}

/// The verifying client config, built once (loading the OS store is slow).
fn verified_config() -> MailResult<Arc<ClientConfig>> {
    static CONFIG: OnceLock<Arc<ClientConfig>> = OnceLock::new();
    if let Some(c) = CONFIG.get() {
        return Ok(c.clone());
    }
    let config = ClientConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .map_err(|e| MailError::Config(format!("TLS setup: {e}")))?
        .with_root_certificates(root_store())
        .with_no_client_auth();
    Ok(CONFIG.get_or_init(|| Arc::new(config)).clone())
}

/// Accepts any certificate chain but still verifies handshake signatures.
/// Only ever used for loopback IP literals; see the module docs.
#[derive(Debug)]
struct LoopbackVerifier(Arc<CryptoProvider>);

impl ServerCertVerifier for LoopbackVerifier {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        match server_name {
            ServerName::IpAddress(ip) if IpAddr::from(*ip).is_loopback() => Ok(ServerCertVerified::assertion()),
            _ => Err(rustls::Error::General("loopback verifier used for a non-loopback host".into())),
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

fn client_config(host: &str) -> MailResult<Arc<ClientConfig>> {
    if !is_loopback(host) {
        return verified_config();
    }
    let provider = provider();
    let config = ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(|e| MailError::Config(format!("TLS setup: {e}")))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(LoopbackVerifier(provider)))
        .with_no_client_auth();
    Ok(Arc::new(config))
}

/// Opens a TCP connection with timeouts, trying each resolved address.
fn tcp_connect(host: &str, port: u16) -> MailResult<TcpStream> {
    let addrs: Vec<SocketAddr> = (host, port)
        .to_socket_addrs()
        .map_err(|e| MailError::Network(format!("cannot resolve {host}: {e}")))?
        .collect();
    let mut last = None;
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, TIMEOUT) {
            Ok(s) => {
                s.set_read_timeout(Some(TIMEOUT)).map_err(net_err)?;
                s.set_write_timeout(Some(TIMEOUT)).map_err(net_err)?;
                let _ = s.set_nodelay(true);
                return Ok(s);
            }
            Err(e) => last = Some(e),
        }
    }
    Err(MailError::Network(match last {
        Some(e) => format!("cannot connect to {host}:{port}: {e}"),
        None => format!("{host} has no addresses"),
    }))
}

fn net_err(e: io::Error) -> MailError {
    MailError::Network(e.to_string())
}

/// A TLS stream that stops reading once the current command's byte budget is
/// spent, so a hostile or broken server cannot make us buffer unbounded data.
pub struct CappedStream {
    inner: StreamOwned<ClientConnection, TcpStream>,
    budget: Arc<AtomicUsize>,
}

impl Read for CappedStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.budget.load(Ordering::Relaxed);
        if left == 0 {
            return Err(io::Error::other("server response exceeds the size limit"));
        }
        let max = buf.len().min(left);
        let n = self.inner.read(&mut buf[..max])?;
        self.budget.fetch_sub(n, Ordering::Relaxed);
        Ok(n)
    }
}

impl Write for CappedStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.inner.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// Reads one CRLF-terminated line byte by byte, so nothing past the line is
/// buffered (bytes a server injects after its STARTTLS reply must not be
/// mistaken for protected data).
fn read_plain_line(tcp: &mut TcpStream) -> MailResult<String> {
    let mut line = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        let n = tcp.read(&mut byte).map_err(net_err)?;
        if n == 0 {
            return Err(MailError::Network("server closed the connection".into()));
        }
        line.push(byte[0]);
        if byte[0] == b'\n' {
            break;
        }
        if line.len() > MAX_PLAIN_LINE {
            return Err(MailError::Parse("server line too long".into()));
        }
    }
    Ok(String::from_utf8_lossy(&line).trim_end().to_string())
}

/// Plain IMAP greeting + `STARTTLS`. Fails unless the server agrees.
fn imap_starttls(tcp: &mut TcpStream) -> MailResult<()> {
    let greeting = read_plain_line(tcp)?;
    let upper = greeting.to_ascii_uppercase();
    if upper.starts_with("* PREAUTH") {
        return Err(MailError::Config("server pre-authenticated the plaintext connection; refusing it".into()));
    }
    if !upper.starts_with("* OK") {
        return Err(MailError::Network(format!("unexpected IMAP greeting: {}", truncate(&greeting))));
    }
    tcp.write_all(b"S1 STARTTLS\r\n").map_err(net_err)?;
    loop {
        let line = read_plain_line(tcp)?;
        let upper = line.to_ascii_uppercase();
        if upper.starts_with("S1 OK") {
            return Ok(());
        }
        if upper.starts_with("S1 ") {
            return Err(MailError::Config(format!(
                "server refused STARTTLS ({}); choose SSL/TLS instead",
                truncate(&line)
            )));
        }
        if upper.starts_with("* BYE") {
            return Err(MailError::Network(format!("server closed the connection: {}", truncate(&line))));
        }
        // Other untagged lines (e.g. CAPABILITY) are ignored.
    }
}

fn truncate(s: &str) -> String {
    s.chars().take(200).collect()
}

/// Opens an IMAP connection secured as configured. For implicit TLS the
/// greeting is still unread; for STARTTLS it has been consumed.
pub struct OpenedImap {
    pub stream: CappedStream,
    pub greeting_pending: bool,
}

pub fn connect_imap(endpoint: &Endpoint, budget: Arc<AtomicUsize>) -> MailResult<OpenedImap> {
    let host = validate_host(&endpoint.host)?;
    validate_port(endpoint.port)?;
    let mut tcp = tcp_connect(&host, endpoint.port)?;
    if endpoint.security == Security::StartTls {
        imap_starttls(&mut tcp)?;
    }
    let name = ServerName::try_from(host.clone())
        .map_err(|_| MailError::Config(format!("invalid server name {host}")))?;
    let conn = ClientConnection::new(client_config(&host)?, name)
        .map_err(|e| MailError::Network(format!("TLS: {e}")))?;
    let mut tls = StreamOwned::new(conn, tcp);
    // Finish the handshake now so certificate errors surface clearly.
    while tls.conn.is_handshaking() {
        tls.conn
            .complete_io(&mut tls.sock)
            .map_err(|e| MailError::Network(format!("TLS handshake with {host} failed: {e}")))?;
    }
    Ok(OpenedImap {
        stream: CappedStream { inner: tls, budget },
        greeting_pending: endpoint.security == Security::Tls,
    })
}

fn native_roots_available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| !rustls_native_certs::load_native_certs().certs.is_empty())
}

/// A blocking SMTP transport for the endpoint. Nothing is sent until used.
pub fn smtp_transport(endpoint: &Endpoint, username: &str, password: &str) -> MailResult<SmtpTransport> {
    let host = validate_host(&endpoint.host)?;
    validate_port(endpoint.port)?;
    let mut params = TlsParameters::builder(host.clone());
    if is_loopback(&host) {
        // Loopback-only exception for Proton Mail Bridge; see the module docs.
        params = params.dangerous_accept_invalid_certs(true);
    } else if !native_roots_available() {
        // lettre's default store is the OS one; use Mozilla's roots when it is empty.
        params = params.certificate_store(CertificateStore::WebpkiRoots);
    }
    let params = params
        .build_rustls()
        .map_err(|e| MailError::Config(format!("TLS setup: {e}")))?;
    let tls = match endpoint.security {
        Security::Tls => Tls::Wrapper(params),
        // `Required` fails when the server does not offer STARTTLS.
        Security::StartTls => Tls::Required(params),
    };
    Ok(SmtpTransport::builder_dangerous(host)
        .port(endpoint.port)
        .tls(tls)
        .timeout(Some(TIMEOUT))
        .credentials(Credentials::new(username.to_string(), password.to_string()))
        .build())
}

/// Maps a lettre error to a [`MailError`]: 535 and other auth failures are
/// `Auth`, timeouts and I/O are `Network`.
pub fn smtp_error(e: lettre::transport::smtp::Error) -> MailError {
    let code = e.status().map(u16::from);
    let text = e.to_string();
    match code {
        Some(530 | 534 | 535 | 538) => MailError::Auth(format!("SMTP login failed: {text}")),
        Some(c) if (400..500).contains(&c) => MailError::Server { status: 503, message: text },
        Some(c) => MailError::Server { status: c, message: text },
        None if e.is_timeout() || e.is_transport_shutdown() => MailError::Network(text),
        None if e.is_tls() => MailError::Network(format!("SMTP TLS: {text}")),
        None if e.is_client() => MailError::Invalid(text),
        None => {
            let lower = text.to_ascii_lowercase();
            if lower.contains("authentication") || lower.contains("credentials") {
                MailError::Auth(format!("SMTP login failed: {text}"))
            } else {
                MailError::Network(text)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_detection() {
        assert!(is_loopback("127.0.0.1"));
        assert!(is_loopback("127.1.2.3"));
        assert!(is_loopback("::1"));
        assert!(is_loopback("[::1]"));
        assert!(!is_loopback("localhost"));
        assert!(!is_loopback("10.0.0.1"));
        assert!(!is_loopback("imap.example.com"));
        assert!(!is_loopback("127.0.0.1.evil.com"));
    }
}
