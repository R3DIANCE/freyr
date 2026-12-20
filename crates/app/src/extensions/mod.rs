//! Extensions: optional features users install from the marketplace.
//!
//! Every extension is native code that ships inside Freyr, so installing one
//! is instant, works offline and runs nothing downloaded. The marketplace
//! catalog itself is live: it is read from `extensions/registry.json` in the
//! repository, so new extensions are announced as soon as they are listed.
//! One that needs a newer Freyr shows "Update to get it" and arrives with the
//! signed auto-update.

pub mod privacy_blur;

use std::collections::BTreeSet;

use gpui::Context;
use serde::Deserialize;

use crate::{
    icons,
    update::{self, Version},
    workspace::Workspace,
};

const MAX_LISTINGS: usize = 200;
const MAX_CATALOG: u64 = 512 * 1024;

/// An extension compiled into this build.
pub struct Builtin {
    pub id: &'static str,
    pub name: &'static str,
    pub tagline: &'static str,
    pub description: &'static str,
    pub category: &'static str,
    pub icon: &'static str,
}

pub const BUILTIN: &[Builtin] = &[privacy_blur::META];

pub fn builtin(id: &str) -> Option<&'static Builtin> {
    BUILTIN.iter().find(|b| b.id == id)
}

/// One entry of the remote catalog.
#[derive(Clone, Debug, Deserialize)]
pub struct Listing {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub tagline: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub icon: String,
    /// The first Freyr version that includes it.
    #[serde(default)]
    pub min_version: Option<String>,
}

#[derive(Deserialize)]
struct Catalog {
    extensions: Vec<Listing>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    /// Part of this build: install or remove at will.
    Ready,
    /// Listed, but needs this newer Freyr.
    NeedsUpdate(Version),
    /// Listed without a release that includes it yet.
    Soon,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub tagline: String,
    pub description: String,
    pub author: String,
    pub category: String,
    pub icon: &'static str,
    pub availability: Availability,
}

fn icon_named(name: &str) -> &'static str {
    match name {
        "eye-off" | "eye" => icons::EYE_OFF,
        "bell" => icons::BELL,
        "sparkles" => icons::SPARKLES,
        "tag" => icons::TAG,
        "star" => icons::STAR,
        "search" => icons::SEARCH,
        "archive" => icons::ARCHIVE,
        "send" => icons::SEND,
        "key" => icons::KEY,
        "globe" => icons::GLOBE,
        _ => icons::BLOCKS,
    }
}

fn clip(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control() || *c == '\n').take(max).collect()
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The marketplace: built-in extensions first, then the rest of the catalog.
/// Offline (`remote == None`) it lists just what this build includes.
pub fn merge(remote: Option<&[Listing]>) -> Vec<Entry> {
    let current = Version::current();
    let mut seen = BTreeSet::new();
    let mut out: Vec<Entry> = Vec::new();
    for b in BUILTIN {
        let listed = remote.and_then(|r| r.iter().find(|l| l.id == b.id));
        seen.insert(b.id.to_string());
        out.push(Entry {
            id: b.id.into(),
            name: b.name.into(),
            tagline: b.tagline.into(),
            description: b.description.into(),
            author: listed.map(|l| clip(&l.author, 40)).filter(|a| !a.is_empty()).unwrap_or_else(|| "Freyr".into()),
            category: b.category.into(),
            icon: b.icon,
            availability: Availability::Ready,
        });
    }
    for l in remote.unwrap_or_default().iter().take(MAX_LISTINGS) {
        if !valid_id(&l.id) || !seen.insert(l.id.clone()) {
            continue;
        }
        let availability = match l.min_version.as_deref().and_then(Version::parse) {
            Some(v) if v > current => Availability::NeedsUpdate(v),
            // Listed for a version we have, but not compiled in: a newer
            // patch must carry it.
            _ => Availability::Soon,
        };
        out.push(Entry {
            id: l.id.clone(),
            name: clip(&l.name, 48),
            tagline: clip(&l.tagline, 120),
            description: clip(&l.description, 600),
            author: clip(&l.author, 40),
            category: clip(&l.category, 24),
            icon: icon_named(&l.icon),
            availability,
        });
    }
    out
}

/// Downloads the catalog (HTTPS only, size-capped).
pub fn fetch() -> Result<Vec<Listing>, String> {
    let url = format!("https://raw.githubusercontent.com/{}/main/extensions/registry.json", update::REPO);
    let catalog: Catalog = update::agent(0)
        .get(&url)
        .call()
        .map_err(|e| format!("Couldn't load the marketplace: {e}"))?
        .body_mut()
        .with_config()
        .limit(MAX_CATALOG)
        .read_json()
        .map_err(|e| format!("The marketplace sent something unexpected: {e}"))?;
    Ok(catalog.extensions)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MarketTab {
    Discover,
    Installed,
}

pub struct Market {
    pub open: bool,
    pub tab: MarketTab,
    pub entries: Vec<Entry>,
    pub loading: bool,
    pub error: Option<String>,
    /// The card whose details are expanded.
    pub selected: Option<String>,
    fetched: bool,
}

impl Default for Market {
    fn default() -> Self {
        Self {
            open: false,
            tab: MarketTab::Discover,
            entries: merge(None),
            loading: false,
            error: None,
            selected: None,
            fetched: false,
        }
    }
}

impl Workspace {
    pub fn extension_installed(&self, id: &str, cx: &gpui::App) -> bool {
        builtin(id).is_some() && self.mail.read(cx).settings().extensions.installed.contains(id)
    }

    pub fn open_extensions(&mut self, cx: &mut Context<Self>) {
        self.account_menu = false;
        self.settings_open = false;
        self.changelog_open = false;
        self.market.open = true;
        if !self.market.fetched && !self.market.loading {
            self.refresh_market(cx);
        }
        cx.notify();
    }

    pub fn close_extensions(&mut self, cx: &mut Context<Self>) {
        self.market.open = false;
        cx.notify();
    }

    pub fn refresh_market(&mut self, cx: &mut Context<Self>) {
        self.market.loading = true;
        self.market.error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async { fetch() }).await;
            this.update(cx, |this, cx| {
                let m = &mut this.market;
                m.loading = false;
                m.fetched = true;
                match result {
                    Ok(list) => m.entries = merge(Some(&list)),
                    Err(e) => {
                        log::warn!("extensions catalog: {e}");
                        m.error = Some(e);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn set_extension_installed(&mut self, id: &str, on: bool, cx: &mut Context<Self>) {
        if builtin(id).is_none() {
            return;
        }
        let id = id.to_string();
        self.set_setting(
            |s| {
                if on {
                    s.extensions.installed.insert(id);
                } else {
                    s.extensions.installed.remove(&id);
                }
            },
            cx,
        );
        // A freshly installed privacy cover starts closed.
        self.privacy.conceal();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listing(id: &str, min: Option<&str>) -> Listing {
        Listing {
            id: id.into(),
            name: format!("Name {id}"),
            tagline: "t".into(),
            description: String::new(),
            author: "someone".into(),
            category: "Focus".into(),
            icon: "bell".into(),
            min_version: min.map(Into::into),
        }
    }

    #[test]
    fn offline_lists_builtins() {
        let all = merge(None);
        assert_eq!(all.len(), BUILTIN.len());
        assert!(all.iter().all(|e| e.availability == Availability::Ready));
        assert!(all.iter().any(|e| e.id == privacy_blur::ID));
    }

    #[test]
    fn catalog_merges_and_sanitises() {
        let remote = vec![
            listing(privacy_blur::ID, Some("0.1.0")),
            listing("future-thing", Some("99.0.0")),
            listing("listed-early", Some("0.0.1")),
            listing("Bad Id!", None),
            listing("future-thing", None),
        ];
        let all = merge(Some(&remote));
        let ids: Vec<_> = all.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, [privacy_blur::ID, "future-thing", "listed-early"]);
        assert_eq!(all[0].availability, Availability::Ready);
        assert_eq!(all[0].author, "someone");
        assert_eq!(all[1].availability, Availability::NeedsUpdate(Version(99, 0, 0)));
        assert_eq!(all[2].availability, Availability::Soon);
    }

    #[test]
    fn registry_file_parses() {
        let text = include_str!("../../../../extensions/registry.json");
        let catalog: Catalog = serde_json::from_str(text).expect("valid registry.json");
        assert!(catalog.extensions.iter().all(|l| valid_id(&l.id)));
        for b in BUILTIN {
            assert!(catalog.extensions.iter().any(|l| l.id == b.id), "{} is listed", b.id);
        }
    }
}
