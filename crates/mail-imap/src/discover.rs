//! Finds an address's mail servers so "Other mail server" needs only an email
//! address and a password.
//!
//! Order: the built-in presets (instant, offline), then `io-pim-discovery`,
//! which asks the domain's own autoconfig, Thunderbird's ISPDB, PACC and DNS
//! SRV records in parallel. Google- and Microsoft-hosted addresses (including
//! custom domains, found by their MX records) are reported as such, so the UI
//! can switch to the matching browser sign-in instead of asking for a password.
//!
//! Privacy and safety:
//! - DNS goes to the system's own resolver. When that can't be reached (on
//!   Windows it is often a dead IPv6 placeholder), lookups go over encrypted
//!   DNS to Cloudflare (1.1.1.1). Either way they reveal only the domain.
//! - Only encrypted endpoints are accepted (`secure_only`: TLS or STARTTLS).
//! - A server named only by an unauthenticated answer (plain DNS) is used only
//!   when its host lies inside the address's domain, so a spoofed DNS reply
//!   can't send the password to someone else's server.
//! - The whole lookup is bounded: a slow resolver or endpoint can't stall setup.

use std::{collections::BTreeSet, net::Ipv6Addr, sync::mpsc, thread, time::Duration};

use io_pim_discovery::{
    compose::{
        client::DiscoveryComposeClientStd,
        config::{
            DiscoveryAuthMethod, DiscoveryConfigSource, DiscoveryConfigTrust, DiscoveryEndpoint,
            DiscoverySecurity, DiscoveryService, DiscoveryServiceConfig,
        },
        providers::DiscoveryKnownProvider,
    },
    shared::dns::system_resolver,
};
use mail_core::{Endpoint, Security, ServerSettings};
use pimalaya_stream::tls::Tls;
use url::{Host, Url};

use crate::presets;

/// What discovery found for an address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Discovered {
    /// Hosted by Google (Gmail or Google Workspace): use Google sign-in.
    Google,
    /// Hosted by Microsoft (Outlook.com or Microsoft 365): use Microsoft sign-in.
    Microsoft,
    /// IMAP and SMTP servers to sign in to with a password.
    Servers(ServerSettings),
    /// Nothing usable was found in time: ask for the servers.
    NotFound,
}

/// Looks up `email`'s mail servers. Blocking; run it off the UI thread. Never
/// takes much longer than `timeout`.
pub fn discover(email: &str, timeout: Duration) -> Discovered {
    let email = email.trim().to_string();
    let Some(domain) = presets::domain_of(&email) else {
        return Discovered::NotFound;
    };
    if let Some(found) = from_preset(&email) {
        return found;
    }

    let (tx, rx) = mpsc::channel();
    let lookup = email.clone();
    // Detached: if it overruns, its answer is simply dropped.
    let spawned = thread::Builder::new().name("mail-discovery".into()).spawn(move || {
        let _ = tx.send(lookup_configs(&lookup, timeout));
    });
    if spawned.is_err() {
        return Discovered::NotFound;
    }
    match rx.recv_timeout(timeout + Duration::from_secs(2)) {
        Ok(configs) => pick(&configs, &email, &domain),
        Err(_) => {
            log::debug!("mail discovery timed out");
            Discovered::NotFound
        }
    }
}

fn from_preset(email: &str) -> Option<Discovered> {
    let preset = presets::for_email(email)?;
    if preset.id == "gmail" {
        return Some(Discovered::Google);
    }
    let endpoint = |e: &presets::PresetEndpoint| Endpoint { host: e.host.to_string(), port: e.port, security: e.security };
    Some(Discovered::Servers(ServerSettings {
        imap: endpoint(&preset.imap),
        smtp: endpoint(&preset.smtp),
        username: email.to_string(),
    }))
}

/// Encrypted DNS (RFC 8484) for when the system resolver can't be used.
const FALLBACK_RESOLVER: &str = "https://cloudflare-dns.com/dns-query";

fn lookup_configs(email: &str, timeout: Duration) -> Vec<DiscoveryServiceConfig> {
    let Some(client) = resolver(email) else {
        log::debug!("mail discovery skipped: no DNS resolver answered");
        return Vec::new();
    };
    let services = BTreeSet::from([DiscoveryService::Imap, DiscoveryService::Smtp]);
    match client.compose_all_within(email, services, timeout) {
        Ok(configs) => configs,
        Err(e) => {
            log::debug!("mail discovery failed: {e}");
            Vec::new()
        }
    }
}

/// The system's resolver when it answers, else encrypted DNS. MX, SRV and TXT
/// lookups need a real resolver: the OS only resolves host names for us.
fn resolver(email: &str) -> Option<DiscoveryComposeClientStd> {
    let system = system_resolver().filter(|u| !matches!(u.host(), Some(Host::Ipv6(ip)) if is_placeholder(&ip)));
    let fallback = Url::parse(FALLBACK_RESOLVER).ok();
    system.into_iter().chain(fallback).find_map(|dns| {
        let client = DiscoveryComposeClientStd::new(dns, Tls::default()).with_secure_only(true);
        client.check_resolver(email).map_err(|e| log::debug!("mail discovery: {e}")).ok().map(|()| client)
    })
}

/// Windows lists the deprecated site-local `fec0:0:0:ffff::1..3` as DNS servers
/// on adapters without IPv6 DNS; nothing answers there.
fn is_placeholder(ip: &Ipv6Addr) -> bool {
    ip.segments()[0] & 0xffc0 == 0xfec0
}

/// Reduces the ranked configs to one answer.
fn pick(configs: &[DiscoveryServiceConfig], email: &str, domain: &str) -> Discovered {
    // A provider rule (domain or MX match) wins: no password is sent anywhere,
    // the user just signs in on Google's or Microsoft's own page.
    for c in configs {
        match c.source {
            DiscoveryConfigSource::Provider(DiscoveryKnownProvider::Google) => return Discovered::Google,
            DiscoveryConfigSource::Provider(DiscoveryKnownProvider::Microsoft) => return Discovered::Microsoft,
            _ => {}
        }
    }
    let first = |service: DiscoveryService| {
        configs.iter().filter(|c| c.service == service).find_map(|c| usable(c, domain))
    };
    let (Some((imap, imap_user)), Some((smtp, _))) = (first(DiscoveryService::Imap), first(DiscoveryService::Smtp))
    else {
        return Discovered::NotFound;
    };
    Discovered::Servers(ServerSettings { imap, smtp, username: imap_user.unwrap_or_else(|| email.to_string()) })
}

/// An encrypted, password-capable endpoint we may send the password to.
fn usable(c: &DiscoveryServiceConfig, domain: &str) -> Option<(Endpoint, Option<String>)> {
    let DiscoveryEndpoint::Tcp { host, port, security } = &c.endpoint else {
        return None;
    };
    let security = match security {
        DiscoverySecurity::Tls => Security::Tls,
        DiscoverySecurity::Starttls => Security::StartTls,
        DiscoverySecurity::Plain => return None,
    };
    // No listed methods means "not advertised", which in practice is password.
    if !c.auth.is_empty() && !c.auth.contains(&DiscoveryAuthMethod::Password) {
        return None;
    }
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() || *port == 0 {
        return None;
    }
    if c.trust == DiscoveryConfigTrust::Unauthenticated && !within(&host, domain) {
        log::debug!("mail discovery: skipping unauthenticated server outside the domain");
        return None;
    }
    let username = c.username.clone().filter(|u| !u.trim().is_empty());
    Some((Endpoint { host, port: *port, security }, username))
}

fn within(host: &str, domain: &str) -> bool {
    let domain = domain.trim_end_matches('.').to_ascii_lowercase();
    host == domain || host.ends_with(&format!(".{domain}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tcp(service: DiscoveryService, host: &str, port: u16, security: DiscoverySecurity) -> DiscoveryServiceConfig {
        DiscoveryServiceConfig {
            service,
            endpoint: DiscoveryEndpoint::Tcp { host: host.into(), port, security },
            username: None,
            auth: vec![DiscoveryAuthMethod::Password],
            source: DiscoveryConfigSource::Ispdb,
            resolved: false,
            trust: DiscoveryConfigTrust::ThirdParty,
        }
    }

    #[test]
    fn presets_answer_offline() {
        assert_eq!(discover("me@gmail.com", Duration::from_millis(1)), Discovered::Google);
        let Discovered::Servers(s) = discover("me@icloud.com", Duration::from_millis(1)) else { panic!() };
        assert_eq!(s.imap.host, "imap.mail.me.com");
        assert_eq!(s.username, "me@icloud.com");
        assert_eq!(discover("not an address", Duration::from_millis(1)), Discovered::NotFound);
    }

    #[test]
    fn picks_encrypted_servers() {
        let configs = vec![
            tcp(DiscoveryService::Imap, "imap.example.org", 143, DiscoverySecurity::Plain),
            tcp(DiscoveryService::Imap, "imap.example.org.", 993, DiscoverySecurity::Tls),
            tcp(DiscoveryService::Smtp, "smtp.example.org", 587, DiscoverySecurity::Starttls),
        ];
        let Discovered::Servers(s) = pick(&configs, "a@example.org", "example.org") else { panic!() };
        assert_eq!((s.imap.host.as_str(), s.imap.port, s.imap.security), ("imap.example.org", 993, Security::Tls));
        assert_eq!((s.smtp.port, s.smtp.security), (587, Security::StartTls));
        assert_eq!(s.username, "a@example.org");
    }

    #[test]
    fn unauthenticated_hosts_must_be_in_the_domain() {
        let mut imap = tcp(DiscoveryService::Imap, "imap.attacker.net", 993, DiscoverySecurity::Tls);
        imap.trust = DiscoveryConfigTrust::Unauthenticated;
        let smtp = tcp(DiscoveryService::Smtp, "smtp.example.org", 465, DiscoverySecurity::Tls);
        assert_eq!(pick(&[imap.clone(), smtp.clone()], "a@example.org", "example.org"), Discovered::NotFound);
        imap.endpoint = DiscoveryEndpoint::Tcp {
            host: "mail.example.org".into(),
            port: 993,
            security: DiscoverySecurity::Tls,
        };
        assert!(matches!(pick(&[imap, smtp], "a@example.org", "example.org"), Discovered::Servers(_)));
        assert!(!within("evilexample.org", "example.org"));
    }

    #[test]
    fn skips_windows_placeholder_dns() {
        assert!(is_placeholder(&"fec0:0:0:ffff::1".parse().unwrap()));
        assert!(!is_placeholder(&"2606:4700:4700::1111".parse().unwrap()));
    }

    #[test]
    fn hosted_domains_use_browser_sign_in() {
        let mut c = tcp(DiscoveryService::Imap, "imap.gmail.com", 993, DiscoverySecurity::Tls);
        c.source = DiscoveryConfigSource::Provider(DiscoveryKnownProvider::Google);
        assert_eq!(pick(&[c.clone()], "a@corp.example", "corp.example"), Discovered::Google);
        c.source = DiscoveryConfigSource::Provider(DiscoveryKnownProvider::Microsoft);
        assert_eq!(pick(&[c], "a@corp.example", "corp.example"), Discovered::Microsoft);
    }

    /// Hits the network; run with `cargo test -p mail-imap -- --ignored discover_live`.
    #[test]
    #[ignore]
    fn discover_live() {
        for email in ["someone@fastmail.com", "someone@posteo.de", "someone@mailbox.org", "someone@anthropic.com", "someone@github.com", "someone@web.de"] {
            eprintln!("{email}: {:?}", discover(email, Duration::from_secs(8)));
        }
    }
}
