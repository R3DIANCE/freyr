//! The opaque sync token for [`mail_core::MailBackend::changes`].
//!
//! Per tracked folder it records UIDVALIDITY, UIDNEXT, the message count,
//! HIGHESTMODSEQ (0 without CONDSTORE) and a window of the newest UIDs. The
//! window lets expunges be detected without QRESYNC, and, when the server has
//! no CONDSTORE, it also carries each message's flag bits so flag changes can
//! be found by comparison.
//!
//! Format: `s1.` + base64url of a compact varint encoding. Decoding is strict
//! and bounded; anything unexpected is `SyncExpired`, which makes the app do a
//! full resync instead of trusting a damaged cursor.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use mail_core::{MailError, MailResult};

use crate::query::validate_mailbox;

const PREFIX: &str = "s1.";
pub const MAX_FOLDERS: usize = 32;
/// Most UIDs remembered per folder.
pub const WINDOW: usize = 500;
const MAX_TOKEN_LEN: usize = 256 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FolderState {
    /// Raw folder name.
    pub folder: String,
    pub uidvalidity: u32,
    pub uidnext: u32,
    pub messages: u32,
    /// HIGHESTMODSEQ, or 0 when the server has no CONDSTORE.
    pub modseq: u64,
    /// Newest UIDs, ascending, with flag bits (see `FlagState::bits`), or
    /// `None` bits when CONDSTORE makes them unnecessary.
    pub window: Vec<(u32, Option<u8>)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncToken {
    pub folders: Vec<FolderState>,
}

impl SyncToken {
    pub fn get(&self, folder: &str) -> Option<&FolderState> {
        self.folders.iter().find(|f| f.folder == folder)
    }

    pub fn encode(&self) -> String {
        let mut out = Vec::new();
        put(&mut out, self.folders.len() as u64);
        for f in &self.folders {
            put(&mut out, f.folder.len() as u64);
            out.extend_from_slice(f.folder.as_bytes());
            put(&mut out, f.uidvalidity.into());
            put(&mut out, f.uidnext.into());
            put(&mut out, f.messages.into());
            put(&mut out, f.modseq);
            let with_bits = f.window.iter().any(|(_, b)| b.is_some());
            out.push(u8::from(with_bits));
            put(&mut out, f.window.len() as u64);
            let mut prev = 0u32;
            for (uid, bits) in &f.window {
                put(&mut out, uid.wrapping_sub(prev).into());
                prev = *uid;
                if with_bits {
                    out.push(bits.unwrap_or(0));
                }
            }
        }
        format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(out))
    }

    pub fn decode(token: &str) -> MailResult<Self> {
        let expired = || MailError::SyncExpired;
        if token.len() > MAX_TOKEN_LEN {
            return Err(expired());
        }
        let body = token.strip_prefix(PREFIX).ok_or_else(expired)?;
        let bytes = URL_SAFE_NO_PAD.decode(body).map_err(|_| expired())?;
        let mut r = Reader { buf: &bytes, pos: 0 };
        let count = r.small(MAX_FOLDERS)?;
        let mut folders = Vec::with_capacity(count);
        for _ in 0..count {
            let len = r.small(1024)?;
            let name = r.bytes(len)?;
            let folder = String::from_utf8(name.to_vec()).map_err(|_| expired())?;
            validate_mailbox(&folder).map_err(|_| expired())?;
            let uidvalidity = r.u32()?;
            let uidnext = r.u32()?;
            let messages = r.u32()?;
            let modseq = r.varint()?;
            let with_bits = match r.byte()? {
                0 => false,
                1 => true,
                _ => return Err(expired()),
            };
            let n = r.small(WINDOW)?;
            let mut window = Vec::with_capacity(n);
            let mut prev = 0u32;
            for _ in 0..n {
                let delta = r.u32()?;
                if delta == 0 {
                    return Err(expired()); // strictly ascending, non-zero
                }
                let uid = prev.checked_add(delta).ok_or_else(expired)?;
                let bits = if with_bits { Some(r.byte()?) } else { None };
                window.push((uid, bits));
                prev = uid;
            }
            if uidvalidity == 0 || folders.iter().any(|f: &FolderState| f.folder == folder) {
                return Err(expired());
            }
            folders.push(FolderState {
                folder,
                uidvalidity,
                uidnext,
                messages,
                modseq,
                window,
            });
        }
        if r.pos != bytes.len() {
            return Err(expired());
        }
        Ok(Self { folders })
    }
}

fn put(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let byte = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    fn byte(&mut self) -> MailResult<u8> {
        let b = *self.buf.get(self.pos).ok_or(MailError::SyncExpired)?;
        self.pos += 1;
        Ok(b)
    }

    fn bytes(&mut self, n: usize) -> MailResult<&[u8]> {
        let end = self.pos.checked_add(n).ok_or(MailError::SyncExpired)?;
        let s = self.buf.get(self.pos..end).ok_or(MailError::SyncExpired)?;
        self.pos = end;
        Ok(s)
    }

    fn varint(&mut self) -> MailResult<u64> {
        let mut v: u64 = 0;
        for shift in (0..64).step_by(7) {
            let b = self.byte()?;
            v |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err(MailError::SyncExpired)
    }

    fn u32(&mut self) -> MailResult<u32> {
        u32::try_from(self.varint()?).map_err(|_| MailError::SyncExpired)
    }

    fn small(&mut self, max: usize) -> MailResult<usize> {
        let v = self.varint()?;
        if v > max as u64 {
            return Err(MailError::SyncExpired);
        }
        Ok(v as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> SyncToken {
        SyncToken {
            folders: vec![
                FolderState {
                    folder: "INBOX".into(),
                    uidvalidity: 1_600_000_000,
                    uidnext: 9001,
                    messages: 4321,
                    modseq: 0,
                    window: vec![(10, Some(1)), (11, Some(3)), (9000, Some(0))],
                },
                FolderState {
                    folder: "[Gmail]/All Mail".into(),
                    uidvalidity: 7,
                    uidnext: u32::MAX,
                    messages: 0,
                    modseq: u64::MAX,
                    window: vec![(1, None), (u32::MAX - 1, None)],
                },
                FolderState {
                    folder: "Empty".into(),
                    uidvalidity: 3,
                    uidnext: 1,
                    ..Default::default()
                },
            ],
        }
    }

    #[test]
    fn round_trip() {
        let t = sample();
        let s = t.encode();
        assert!(s.starts_with("s1."));
        assert!(s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)));
        assert_eq!(SyncToken::decode(&s).unwrap(), t);
        assert_eq!(SyncToken::decode(&SyncToken::default().encode()).unwrap(), SyncToken::default());
    }

    #[test]
    fn full_window_stays_small() {
        let window: Vec<_> = (1..=WINDOW as u32).map(|u| (u * 2, Some(1))).collect();
        let t = SyncToken {
            folders: vec![FolderState {
                folder: "INBOX".into(),
                uidvalidity: 1,
                uidnext: 2000,
                messages: 500,
                modseq: 0,
                window,
            }],
        };
        let s = t.encode();
        assert!(s.len() < 1500, "{}", s.len());
        assert_eq!(SyncToken::decode(&s).unwrap(), t);
    }

    #[test]
    fn rejects_garbage() {
        let good = sample().encode();
        for bad in [
            "".to_string(),
            "s1".into(),
            "s2.AA".into(),
            "s1.!!".into(),
            format!("{good}AA"),
            good[..good.len() - 3].to_string(),
            "123456".into(),
        ] {
            assert!(matches!(SyncToken::decode(&bad), Err(MailError::SyncExpired)), "{bad}");
        }
        // Zero UID delta (not strictly ascending).
        let mut raw = Vec::new();
        for v in [1u64, 5] {
            put(&mut raw, v);
        }
        raw.extend_from_slice(b"INBOX");
        for v in [1u64, 2, 1, 0] {
            put(&mut raw, v);
        }
        raw.push(0);
        for v in [2u64, 5, 0] {
            put(&mut raw, v);
        }
        let tok = format!("s1.{}", URL_SAFE_NO_PAD.encode(&raw));
        assert!(SyncToken::decode(&tok).is_err());
    }
}
