//! Extensions: optional features users install from the marketplace.
//!
//! Every extension is native code that ships inside Freyr, so installing one
//! is instant, works offline and runs nothing downloaded. The marketplace
//! catalog itself is live: it is read from `extensions/registry.json` in the
//! repository, so new extensions are announced as soon as they are listed.
//! One that needs a newer Freyr shows "Update to get it" and arrives with the
//! signed auto-update.
//!
//! Likes and popularity come from GitHub: each listing may name an issue,
//! people react to it with 👍 or ❤️ and comment, and the hourly stats workflow
//! copies those counts into stats.json on the `stats` branch. Freyr reads that
//! file; it never signs in to GitHub, so "Like" opens the issue in the browser.

pub mod privacy_blur;

use std::{
    collections::{BTreeMap, BTreeSet},
    time::{SystemTime, UNIX_EPOCH},
};

use gpui::{AppContext as _, Context, Entity};
use serde::Deserialize;

use crate::{
    components::text_input::TextInput,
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
    /// When it was listed (YYYY-MM-DD), for "Newest".
    #[serde(default)]
    pub added: Option<String>,
    /// The GitHub issue people react to (likes) and comment on.
    #[serde(default)]
    pub issue: Option<u32>,
}

/// Reaction counts for one extension, from stats.json.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct ExtStats {
    /// 👍 + ❤️ on its issue.
    #[serde(default)]
    pub likes: u32,
    /// All positive reactions on its issue.
    #[serde(default)]
    pub reactions: u32,
    #[serde(default)]
    pub comments: u32,
}

impl ExtStats {
    /// Positive reactions, with a comment worth two.
    pub fn popularity(&self) -> u32 {
        self.reactions.saturating_add(self.comments.saturating_mul(2))
    }
}

#[derive(Deserialize, Default)]
struct StatsFile {
    #[serde(default)]
    extensions: BTreeMap<String, ExtStats>,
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
    /// Days since 1970-01-01 when it was listed.
    pub added: Option<i64>,
    pub issue: Option<u32>,
    pub stats: ExtStats,
}

impl Entry {
    pub fn issue_url(&self) -> Option<String> {
        self.issue.map(|n| format!("https://github.com/{}/issues/{n}", update::REPO))
    }

    /// Listed within the last 30 days.
    pub fn is_new(&self, today: i64) -> bool {
        self.added.is_some_and(|d| (0..=30).contains(&(today - d)))
    }
}

/// Days since 1970-01-01 for a `YYYY-MM-DD` date (proleptic Gregorian).
pub fn parse_date(s: &str) -> Option<i64> {
    let mut it = s.trim().splitn(3, '-');
    let y: i64 = it.next()?.parse().ok()?;
    let m: i64 = it.next()?.parse().ok()?;
    let d: i64 = it.next()?.parse().ok()?;
    if !(1970..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Howard Hinnant's days_from_civil.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// "Dec 20, 2026" for days since 1970-01-01.
pub fn format_date(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{} {d}, {y}", MONTHS[(m - 1) as usize])
}

pub fn today() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| (d.as_secs() / 86_400) as i64).unwrap_or(0)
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
pub fn merge(remote: Option<&[Listing]>, stats: &BTreeMap<String, ExtStats>) -> Vec<Entry> {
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
            added: listed.and_then(|l| l.added.as_deref()).and_then(parse_date),
            issue: listed.and_then(|l| l.issue),
            stats: stats.get(b.id).copied().unwrap_or_default(),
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
            added: l.added.as_deref().and_then(parse_date),
            issue: l.issue,
            stats: stats.get(&l.id).copied().unwrap_or_default(),
        });
    }
    out
}

/// Downloads the catalog and the like counts (HTTPS only, size-capped). The
/// counts are optional: without them every extension shows zero.
pub fn fetch() -> Result<(Vec<Listing>, BTreeMap<String, ExtStats>), String> {
    let listings = fetch_catalog()?;
    let url = format!("https://raw.githubusercontent.com/{}/stats/stats.json", update::REPO);
    let stats = update::agent(0)
        .get(&url)
        .call()
        .ok()
        .and_then(|mut r| r.body_mut().with_config().limit(MAX_CATALOG).read_json::<StatsFile>().ok())
        .unwrap_or_default()
        .extensions;
    Ok((listings, stats))
}

fn fetch_catalog() -> Result<Vec<Listing>, String> {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarketSort {
    Popular,
    Newest,
    Liked,
    Name,
}

impl MarketSort {
    pub const ALL: [MarketSort; 4] = [MarketSort::Popular, MarketSort::Newest, MarketSort::Liked, MarketSort::Name];

    pub fn label(self) -> &'static str {
        match self {
            MarketSort::Popular => "Popular",
            MarketSort::Newest => "Newest",
            MarketSort::Liked => "Most liked",
            MarketSort::Name => "A–Z",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            MarketSort::Popular => icons::TRENDING_UP,
            MarketSort::Newest => icons::CLOCK,
            MarketSort::Liked => icons::HEART,
            MarketSort::Name => icons::SORT_AZ,
        }
    }
}

/// Indices of `entries` to show, in order. `installed` says whether an entry is
/// installed; `only_installed` is the Installed tab. The query matches name,
/// tagline, description, author and category, case-insensitively, all words.
pub fn visible(
    entries: &[Entry],
    installed: impl Fn(&Entry) -> bool,
    only_installed: bool,
    category: Option<&str>,
    query: &str,
    sort: MarketSort,
) -> Vec<usize> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut out: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| !only_installed || installed(e))
        .filter(|(_, e)| category.is_none_or(|c| e.category.eq_ignore_ascii_case(c)))
        .filter(|(_, e)| {
            let hay = format!("{} {} {} {} {}", e.name, e.tagline, e.description, e.author, e.category).to_lowercase();
            words.iter().all(|w| hay.contains(w))
        })
        .map(|(i, _)| i)
        .collect();
    let rank = |e: &Entry| match e.availability {
        Availability::Ready => 0,
        Availability::NeedsUpdate(_) => 1,
        Availability::Soon => 2,
    };
    out.sort_by(|&a, &b| {
        let (x, y) = (&entries[a], &entries[b]);
        let primary = match sort {
            MarketSort::Popular => y.stats.popularity().cmp(&x.stats.popularity()),
            MarketSort::Newest => y.added.cmp(&x.added),
            MarketSort::Liked => y.stats.likes.cmp(&x.stats.likes),
            MarketSort::Name => std::cmp::Ordering::Equal,
        };
        primary
            .then_with(|| rank(x).cmp(&rank(y)))
            .then_with(|| x.name.to_lowercase().cmp(&y.name.to_lowercase()))
    });
    out
}

/// Categories present in the catalog, sorted.
pub fn categories(entries: &[Entry]) -> Vec<String> {
    let set: BTreeSet<String> = entries.iter().filter(|e| !e.category.is_empty()).map(|e| e.category.clone()).collect();
    set.into_iter().collect()
}

pub struct Market {
    pub open: bool,
    pub tab: MarketTab,
    pub sort: MarketSort,
    pub category: Option<String>,
    pub search: Entity<TextInput>,
    pub entries: Vec<Entry>,
    pub loading: bool,
    pub error: Option<String>,
    /// The card whose details are expanded.
    pub selected: Option<String>,
    fetched: bool,
}

impl Market {
    pub fn new(cx: &mut Context<Workspace>) -> Self {
        Self {
            open: false,
            tab: MarketTab::Discover,
            sort: MarketSort::Popular,
            category: None,
            search: cx.new(|cx| TextInput::new("Search extensions", false, cx)),
            entries: merge(None, &BTreeMap::new()),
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
                    Ok((list, stats)) => m.entries = merge(Some(&list), &stats),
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
            added: None,
            issue: None,
        }
    }

    #[test]
    fn offline_lists_builtins() {
        let all = merge(None, &BTreeMap::new());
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
        let all = merge(Some(&remote), &BTreeMap::new());
        let ids: Vec<_> = all.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, [privacy_blur::ID, "future-thing", "listed-early"]);
        assert_eq!(all[0].availability, Availability::Ready);
        assert_eq!(all[0].author, "someone");
        assert_eq!(all[1].availability, Availability::NeedsUpdate(Version(99, 0, 0)));
        assert_eq!(all[2].availability, Availability::Soon);
    }

    #[test]
    fn dates_round_trip() {
        assert_eq!(parse_date("1970-01-01"), Some(0));
        let d = parse_date("2026-12-20").unwrap();
        assert_eq!(format_date(d), "Dec 20, 2026");
        assert_eq!(format_date(parse_date("2024-02-29").unwrap()), "Feb 29, 2024");
        assert_eq!(parse_date("2026-13-01"), None);
        assert_eq!(parse_date("soon"), None);
    }

    fn entry(id: &str, cat: &str, added: &str, likes: u32, reactions: u32, comments: u32) -> Entry {
        Entry {
            id: id.into(),
            name: id.into(),
            tagline: format!("does {id} things"),
            description: String::new(),
            author: "someone".into(),
            category: cat.into(),
            icon: icons::BLOCKS,
            availability: Availability::Ready,
            added: parse_date(added),
            issue: None,
            stats: ExtStats { likes, reactions, comments },
        }
    }

    #[test]
    fn filters_and_sorts() {
        let all = vec![
            entry("beta", "Focus", "2026-01-10", 5, 6, 0),
            entry("alpha", "Privacy", "2026-03-01", 1, 1, 4),
            entry("gamma", "Focus", "2025-12-01", 9, 9, 0),
        ];
        let names = |ix: Vec<usize>| ix.into_iter().map(|i| all[i].id.clone()).collect::<Vec<_>>();
        let none = |_: &Entry| false;
        assert_eq!(names(visible(&all, none, false, None, "", MarketSort::Popular)), ["alpha", "gamma", "beta"]);
        assert_eq!(names(visible(&all, none, false, None, "", MarketSort::Newest)), ["alpha", "beta", "gamma"]);
        assert_eq!(names(visible(&all, none, false, None, "", MarketSort::Liked)), ["gamma", "beta", "alpha"]);
        assert_eq!(names(visible(&all, none, false, None, "", MarketSort::Name)), ["alpha", "beta", "gamma"]);
        assert_eq!(names(visible(&all, none, false, Some("focus"), "", MarketSort::Name)), ["beta", "gamma"]);
        assert_eq!(names(visible(&all, none, false, None, "GAMMA things", MarketSort::Name)), ["gamma"]);
        let only_beta = |e: &Entry| e.id == "beta";
        assert_eq!(names(visible(&all, only_beta, true, None, "", MarketSort::Name)), ["beta"]);
        assert_eq!(categories(&all), ["Focus", "Privacy"]);
        let today = parse_date("2026-03-15").unwrap();
        assert!(all[1].is_new(today) && !all[0].is_new(today));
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
