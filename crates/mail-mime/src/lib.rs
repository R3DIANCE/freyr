//! Shared MIME handling for every provider: header decoding and plain-text body
//! extraction (`mail-parser`), and safe message building (`mail-builder`).
//! Bodies are reduced to plain text: HTML is converted, nothing remote is fetched.

use base64::{
    alphabet,
    engine::{general_purpose::URL_SAFE_NO_PAD, DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
    Engine,
};
use mail_builder::MessageBuilder;
use mail_core::{sanitize_display, MessageBody, OutgoingMessage};
use mail_parser::{HeaderValue, MessageParser, MimeHeaders};

use mail_core::{MailError, MailResult as Result};

const MAX_TEXT_CHARS: usize = 200_000;

/// Gmail emits base64url, sometimes padded: accept both.
const B64URL: GeneralPurpose = GeneralPurpose::new(
    &alphabet::URL_SAFE,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

pub fn decode_b64url(data: &str) -> Result<Vec<u8>> {
    B64URL
        .decode(data.trim())
        .map_err(|e| MailError::Parse(format!("base64: {e}")))
}

pub fn encode_b64url(data: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(data)
}

/// Decoded header fields we care about.
#[derive(Default)]
pub struct Headers {
    pub from_name: String,
    pub from_addr: String,
    pub to: String,
    pub cc: String,
    pub subject: String,
    pub message_id: Option<String>,
    pub references: Vec<String>,
}

/// Decodes RFC 2047 words and addresses by letting mail-parser read a
/// synthetic header block built from Gmail's metadata headers.
pub fn parse_headers(pairs: &[(String, String)]) -> Headers {
    let mut block = String::new();
    for (name, value) in pairs {
        // Header values from the API are unfolded; strip any stray line breaks.
        let value: String = value.chars().filter(|c| *c != '\r' && *c != '\n').collect();
        block.push_str(name);
        block.push_str(": ");
        block.push_str(&value);
        block.push_str("\r\n");
    }
    block.push_str("\r\n");
    parse_raw_headers(block.as_bytes())
}

/// Decodes a raw RFC 5322 header block (e.g. IMAP `BODY.PEEK[HEADER.FIELDS (...)]`).
pub fn parse_raw_headers(raw: &[u8]) -> Headers {
    let Some(msg) = MessageParser::default().parse_headers(raw) else {
        return Headers::default();
    };
    let (from_name, from_addr) = msg
        .from()
        .and_then(|a| a.first())
        .map(|a| {
            (
                a.name().unwrap_or_default().to_string(),
                a.address().unwrap_or_default().to_string(),
            )
        })
        .unwrap_or_default();
    let list = |addr: Option<&mail_parser::Address>| -> String {
        addr.map(|a| {
            a.iter()
                .map(|x| match (x.name(), x.address()) {
                    (Some(n), Some(e)) if !n.is_empty() => format!("{n} <{e}>"),
                    (_, Some(e)) => e.to_string(),
                    (Some(n), None) => n.to_string(),
                    _ => String::new(),
                })
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default()
    };
    let references = match msg.references() {
        HeaderValue::Text(t) => vec![t.to_string()],
        HeaderValue::TextList(l) => l.iter().map(|s| s.to_string()).collect(),
        _ => Vec::new(),
    };
    Headers {
        from_name: sanitize_display(&from_name),
        from_addr: sanitize_display(&from_addr),
        to: sanitize_display(&list(msg.to())),
        cc: sanitize_display(&list(msg.cc())),
        subject: sanitize_display(msg.subject().unwrap_or_default()),
        message_id: msg.message_id().map(str::to_owned),
        references,
    }
}

/// Extracts readable text and attachment names from a raw RFC 822 message.
pub fn parse_body(raw: &[u8]) -> Result<MessageBody> {
    let msg = MessageParser::default()
        .parse(raw)
        .ok_or_else(|| MailError::Parse("unreadable message".into()))?;
    // body_text converts text/html parts to text when no text/plain exists.
    let text = msg.body_text(0).map(|t| t.into_owned()).unwrap_or_default();
    let attachments = msg
        .attachments()
        .map(|part| {
            part.attachment_name()
                .map(sanitize_display)
                .unwrap_or_else(|| "attachment".to_string())
        })
        .collect();
    Ok(MessageBody {
        text: tidy_text(&text),
        attachments,
    })
}

/// Normalizes line endings, drops spoofing characters, collapses blank runs
/// and caps size so a hostile message cannot stall layout.
fn tidy_text(text: &str) -> String {
    let text = sanitize_display(&text.replace("\r\n", "\n").replace('\r', "\n"));
    let mut out = String::with_capacity(text.len().min(MAX_TEXT_CHARS));
    let mut blank_run = 0;
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            blank_run += 1;
            if blank_run > 1 {
                continue;
            }
        } else {
            blank_run = 0;
        }
        out.push_str(line);
        out.push('\n');
        if out.len() > MAX_TEXT_CHARS {
            out.push_str("\n[Message truncated]\n");
            break;
        }
    }
    out.trim().to_string()
}

/// Builds an RFC 5322 message. `mail-builder` encodes every header, so user
/// input cannot inject extra headers.
pub fn build_raw(from_email: &str, msg: &OutgoingMessage) -> Result<Vec<u8>> {
    let subject: String = msg.subject.chars().filter(|c| !c.is_control()).collect();
    let mut builder = MessageBuilder::new()
        .from(from_email.to_string())
        .subject(subject)
        .text_body(msg.body.replace("\r\n", "\n").replace('\n', "\r\n"));
    if !msg.to.is_empty() {
        builder = builder.to(msg.to.clone());
    }
    if !msg.cc.is_empty() {
        builder = builder.cc(msg.cc.clone());
    }
    let strip = |id: &str| id.trim().trim_start_matches('<').trim_end_matches('>').to_string();
    if let Some(reply_to) = &msg.in_reply_to {
        builder = builder.in_reply_to(strip(reply_to));
        let mut refs: Vec<String> = msg.references.iter().map(|r| strip(r)).collect();
        refs.push(strip(reply_to));
        refs.dedup();
        builder = builder.references(refs);
    }
    builder
        .write_to_vec()
        .map_err(|e| MailError::Invalid(format!("could not build message: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_encoded_words() {
        let h = parse_headers(&[
            ("From".into(), "=?UTF-8?B?SsO8cmdlbg==?= <j@example.com>".into()),
            ("Subject".into(), "=?UTF-8?Q?Gr=C3=BC=C3=9Fe?=".into()),
            ("To".into(), "a@b.co, Bob <bob@c.de>".into()),
        ]);
        assert_eq!(h.from_name, "Jürgen");
        assert_eq!(h.from_addr, "j@example.com");
        assert_eq!(h.subject, "Grüße");
        assert_eq!(h.to, "a@b.co, Bob <bob@c.de>");
    }

    #[test]
    fn html_only_body_becomes_text() {
        let raw = b"Content-Type: text/html; charset=utf-8\r\n\r\n<p>Hello <b>there</b></p><img src=\"https://tracker.example/x.png\">";
        let body = parse_body(raw).unwrap();
        assert!(body.text.contains("Hello"));
        assert!(!body.text.contains("tracker"));
    }

    #[test]
    fn builder_resists_header_injection() {
        let msg = OutgoingMessage {
            to: vec!["a@b.co".into()],
            subject: "hi\r\nBcc: evil@x.y".into(),
            body: "body".into(),
            ..Default::default()
        };
        let raw = String::from_utf8(build_raw("me@x.co", &msg).unwrap()).unwrap();
        assert!(!raw.contains("\r\nBcc:"));
    }

    #[test]
    fn b64_roundtrip() {
        let data = b"\x00\xffhello?";
        assert_eq!(decode_b64url(&encode_b64url(data)).unwrap(), data);
        assert_eq!(decode_b64url("aGk=").unwrap(), b"hi");
    }
}
