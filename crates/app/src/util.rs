//! Small formatting helpers.

use jiff::{tz::TimeZone, Timestamp, Zoned};

pub fn hash(s: &str) -> u32 {
    s.bytes()
        .fold(7u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32))
}

pub fn initials(name: &str) -> String {
    let words: String = name
        .split(|c: char| c.is_whitespace() || c == '@' || c == '.')
        .filter_map(|w| w.chars().find(|c| c.is_alphanumeric()))
        .take(2)
        .collect();
    if words.is_empty() {
        "?".into()
    } else {
        words.to_uppercase()
    }
}

/// "14:05" today, "Mon" this week, "Mar 3" this year, else "2023-03-03".
pub fn short_date(ms: i64) -> String {
    let Some(z) = zoned(ms) else { return String::new() };
    let now = Zoned::now();
    if z.date() == now.date() {
        z.strftime("%H:%M").to_string()
    } else if (now.date() - z.date()).get_days().abs() < 7 && z.date() < now.date() {
        z.strftime("%a").to_string()
    } else if z.year() == now.year() {
        z.strftime("%b %-d").to_string()
    } else {
        z.strftime("%Y-%m-%d").to_string()
    }
}

/// "Mon, Mar 3, 2025 at 14:05"
pub fn long_date(ms: i64) -> String {
    zoned(ms)
        .map(|z| z.strftime("%a, %b %-d, %Y at %H:%M").to_string())
        .unwrap_or_default()
}

fn zoned(ms: i64) -> Option<Zoned> {
    if ms <= 0 {
        return None;
    }
    Timestamp::from_millisecond(ms)
        .ok()
        .map(|t| t.to_zoned(TimeZone::system()))
}

pub fn non_empty(s: &str, fallback: &str) -> String {
    if s.trim().is_empty() {
        fallback.to_string()
    } else {
        s.to_string()
    }
}
