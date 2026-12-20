//! Text analysis for the reader: links, paragraph direction and word bounds.
//! Pure functions, so they're easy to test.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

/// A link found in plain text: its byte range and the URL to open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub range: Range<usize>,
    pub url: String,
}

const MAX_LINKS: usize = 500;

fn trim_token(token: &str) -> (usize, &str) {
    let start = token.len() - token.trim_start_matches(['(', '<', '[', '"', '\'', '«', '“']).len();
    let mut t = &token[start..];
    loop {
        let before = t.len();
        t = t.trim_end_matches(['.', ',', ';', ':', '!', '?', '"', '\'', '>', ']', '»', '”']);
        // Keep a closing paren that belongs to the URL, e.g. wiki/Foo_(bar).
        if t.ends_with(')') && t.matches('(').count() < t.matches(')').count() {
            t = &t[..t.len() - 1];
        }
        if t.len() == before {
            break;
        }
    }
    (start, t)
}

fn valid_host(host: &str) -> bool {
    let host = host.split(':').next().unwrap_or("");
    host.contains('.')
        && !host.starts_with('.')
        && !host.ends_with('.')
        && host.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '.')
}

fn is_email(t: &str) -> bool {
    let Some((user, domain)) = t.split_once('@') else { return false };
    !user.is_empty()
        && user.chars().all(|c| c.is_alphanumeric() || "._%+-".contains(c))
        && valid_host(domain)
        && domain.rsplit('.').next().is_some_and(|tld| tld.len() >= 2 && tld.chars().all(char::is_alphabetic))
}

/// Finds http(s) URLs, `www.` addresses and email addresses.
pub fn find_links(text: &str) -> Vec<Link> {
    let mut out = Vec::new();
    let mut offset = 0;
    for token in text.split_inclusive(char::is_whitespace) {
        let at = offset;
        offset += token.len();
        let token = token.trim_end();
        if token.len() < 4 {
            continue;
        }
        let (lead, t) = trim_token(token);
        let lower = t.to_ascii_lowercase();
        let url = if let Some(rest) = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://")) {
            let host = rest.split(['/', '?', '#']).next().unwrap_or("");
            valid_host(host).then(|| t.to_string())
        } else if lower.starts_with("www.") {
            let host = t.split(['/', '?', '#']).next().unwrap_or("");
            valid_host(host).then(|| format!("https://{t}"))
        } else if let Some(addr) = lower.strip_prefix("mailto:") {
            is_email(addr).then(|| t.to_string())
        } else if is_email(t) {
            Some(format!("mailto:{t}"))
        } else {
            None
        };
        if let Some(url) = url {
            out.push(Link { range: at + lead..at + lead + t.len(), url });
            if out.len() >= MAX_LINKS {
                break;
            }
        }
    }
    out
}

/// Only these schemes are ever opened from a message.
pub fn safe_to_open(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://") || lower.starts_with("mailto:")
}

fn is_rtl_char(c: char) -> bool {
    matches!(c as u32,
        0x0590..=0x08FF      // Hebrew, Arabic, Syriac, Thaana, NKo, Samaritan, Mandaic
        | 0xFB1D..=0xFDFF    // Hebrew and Arabic presentation forms A
        | 0xFE70..=0xFEFF    // Arabic presentation forms B
        | 0x10800..=0x10FFF  // historic RTL scripts
        | 0x1E800..=0x1EFFF) // Adlam and others
}

/// Paragraph direction by its first strong character (Unicode's P2/P3 rule).
pub fn is_rtl(text: &str) -> bool {
    for c in text.chars() {
        if is_rtl_char(c) {
            return true;
        }
        if c.is_alphabetic() {
            return false;
        }
    }
    false
}

/// The word (or run of punctuation/space) around byte `ix`.
pub fn word_at(text: &str, ix: usize) -> Range<usize> {
    for (start, word) in text.split_word_bound_indices() {
        let end = start + word.len();
        if ix < end || end == text.len() {
            return start..end;
        }
    }
    ix..ix
}

#[cfg(test)]
mod tests {
    use super::*;

    fn urls(text: &str) -> Vec<(&str, String)> {
        find_links(text).into_iter().map(|l| (&text[l.range], l.url)).collect()
    }

    #[test]
    fn finds_links() {
        assert_eq!(
            urls("See https://example.com/a?b=1, or (www.example.org/x). Mail me: a.b@ex-ample.co!"),
            [
                ("https://example.com/a?b=1", "https://example.com/a?b=1".to_string()),
                ("www.example.org/x", "https://www.example.org/x".to_string()),
                ("a.b@ex-ample.co", "mailto:a.b@ex-ample.co".to_string()),
            ]
        );
        assert_eq!(
            urls("https://en.wikipedia.org/wiki/Foo_(bar) end"),
            [("https://en.wikipedia.org/wiki/Foo_(bar)", "https://en.wikipedia.org/wiki/Foo_(bar)".to_string())]
        );
        assert!(urls("not a link: http://localhost or user@host or 1.5 or javascript:alert(1)").is_empty());
    }

    #[test]
    fn only_safe_schemes_open() {
        assert!(safe_to_open("https://x.y") && safe_to_open("mailto:a@b.co"));
        assert!(!safe_to_open("javascript:alert(1)") && !safe_to_open("file:///etc/passwd"));
    }

    #[test]
    fn detects_direction() {
        assert!(is_rtl("שלום! התמונות"));
        assert!(is_rtl("  123 — مرحبا"));
        assert!(!is_rtl("Hello שלום"));
        assert!(!is_rtl("42"));
    }

    #[test]
    fn selects_words() {
        let t = "hello, wide world";
        assert_eq!(&t[word_at(t, 8)], "wide");
        assert_eq!(&t[word_at(t, 0)], "hello");
        assert_eq!(&t[word_at(t, t.len())], "world");
    }
}
