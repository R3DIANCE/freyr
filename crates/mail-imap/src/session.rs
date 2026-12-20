//! One authenticated IMAP connection and the commands built on it.
//!
//! [`Conn`] wraps an `imap::Session` with the server's capabilities, the
//! cached folder list and the currently selected mailbox. Every command arms
//! the stream's byte budget first (see [`crate::net::CappedStream`]).

use std::{
    collections::HashSet,
    fmt,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use imap::types::{Flag, Mailbox as ImapMailbox};
use imap_proto::NameAttribute;
use mail_core::{MailError, MailResult, ServerSettings};

use crate::{
    folders::{FlagState, FolderList, RawFolder, Role},
    ids::MessageRef,
    net::{self, CappedStream},
    query::{escape_quoted, quote_mailbox, uid_set, validate_mailbox, Literals},
    sync::{FolderState, WINDOW},
};

pub type Session = imap::Session<CappedStream>;

/// Budget for ordinary commands.
pub const SMALL_BUDGET: usize = 32 * 1024 * 1024;
/// Largest message body fetched.
pub const MAX_MESSAGE_BYTES: usize = 64 * 1024 * 1024;
/// The folder list is re-read after this long.
const FOLDER_TTL: Duration = Duration::from_secs(10 * 60);

/// Server capabilities that change how we talk to it.
#[derive(Clone, Copy, Debug)]
pub struct Caps {
    /// RFC 6851 `MOVE`.
    pub mv: bool,
    /// RFC 4315 `UIDPLUS` (`UID EXPUNGE`, `APPENDUID`).
    pub uidplus: bool,
    /// RFC 7162 `CONDSTORE` (`HIGHESTMODSEQ`, `CHANGEDSINCE`).
    pub condstore: bool,
    pub literals: Literals,
    /// Gmail's `X-GM-EXT-1` (`X-GM-LABELS`, `X-GM-RAW`).
    pub gmail: bool,
}

impl Caps {
    fn from_caps(caps: &imap::types::Capabilities) -> Self {
        Self {
            mv: caps.has_str("MOVE"),
            uidplus: caps.has_str("UIDPLUS"),
            condstore: caps.has_str("CONDSTORE") || caps.has_str("QRESYNC"),
            literals: if caps.has_str("LITERAL+") {
                Literals::Plus
            } else if caps.has_str("LITERAL-") {
                Literals::Minus
            } else {
                Literals::Sync
            },
            gmail: caps.has_str("X-GM-EXT-1"),
        }
    }
}

/// The mailbox currently selected on the connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selected {
    pub name: String,
    pub uidvalidity: u32,
    /// `None` when the server did not say (rare).
    pub uidnext: Option<u32>,
    pub exists: u32,
    /// HIGHESTMODSEQ, 0 without CONDSTORE.
    pub modseq: u64,
}

/// SASL PLAIN, used instead of LOGIN when the password is not plain ASCII.
struct Plain<'a> {
    user: &'a str,
    pass: &'a str,
}

impl imap::Authenticator for Plain<'_> {
    type Response = Vec<u8>;
    fn process(&self, _challenge: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.user.len() + self.pass.len() + 2);
        out.push(0);
        out.extend_from_slice(self.user.as_bytes());
        out.push(0);
        out.extend_from_slice(self.pass.as_bytes());
        out
    }
}

impl fmt::Debug for Plain<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Plain").field("user", &self.user).finish_non_exhaustive()
    }
}

/// Maps an `imap` error to a [`MailError`].
pub fn imap_err(e: imap::Error) -> MailError {
    use imap::Error as E;
    match e {
        E::Io(e) => MailError::Network(e.to_string()),
        E::ConnectionLost => MailError::Network("connection lost".into()),
        E::Bye(b) => MailError::Network(format!("server closed the connection: {}", b.information)),
        E::TagMismatch(_) => MailError::Network("IMAP protocol out of sync".into()),
        E::No(no) => {
            let info = no.information;
            let upper = info.to_ascii_uppercase();
            if matches!(no.code, Some(imap_proto::ResponseCode::TryCreate)) || upper.contains("NONEXISTENT") {
                MailError::NotFound
            } else if upper.contains("UNAVAILABLE") || upper.contains("INUSE") {
                MailError::Server { status: 503, message: info }
            } else if upper.contains("OVERQUOTA") || upper.contains("LIMIT") {
                MailError::Server { status: 429, message: info }
            } else {
                MailError::Server { status: 400, message: info }
            }
        }
        E::Bad(bad) => MailError::Server { status: 400, message: format!("rejected command: {}", bad.information) },
        E::Parse(p) => MailError::Parse(p.to_string()),
        E::Validate(v) => MailError::Invalid(v.to_string()),
        E::Unexpected(_) | E::MissingStatusResponse => MailError::Parse("unexpected IMAP response".into()),
        E::Append => MailError::Server { status: 400, message: "server refused the message".into() },
        other => MailError::Network(other.to_string()),
    }
}

pub struct Conn {
    session: Session,
    budget: Arc<AtomicUsize>,
    pub caps: Caps,
    folders: Option<(FolderList, Instant)>,
    selected: Option<Selected>,
    pub last_used: Instant,
}

impl Conn {
    /// Connects, secures and logs in. NO/BAD on login is [`MailError::Auth`].
    pub fn open(settings: &ServerSettings, password: &str) -> MailResult<Self> {
        let budget = Arc::new(AtomicUsize::new(SMALL_BUDGET));
        let opened = net::connect_imap(&settings.imap, budget.clone())?;
        let mut client = imap::Client::new(opened.stream);
        if opened.greeting_pending {
            let greeting = client.read_greeting().map_err(imap_err)?;
            if greeting.to_ascii_uppercase().starts_with(b"* BYE") {
                return Err(MailError::Network(format!(
                    "server refused the connection: {}",
                    String::from_utf8_lossy(&greeting).trim()
                )));
            }
        }
        let user = settings.username.as_str();
        if user.is_empty() || user.contains(['\r', '\n', '\0']) || password.contains(['\r', '\n', '\0']) {
            return Err(MailError::Auth("user name or password contains invalid characters".into()));
        }
        let pre_caps = client.capabilities().map_err(imap_err)?;
        let use_plain = !(user.is_ascii() && password.is_ascii()) && pre_caps.has_str("AUTH=PLAIN");
        drop(pre_caps);
        let login = if use_plain {
            client.authenticate("PLAIN", &Plain { user, pass: password })
        } else {
            client.login(user, password)
        };
        let mut session = login.map_err(|(e, _)| match e {
            imap::Error::No(n) => MailError::Auth(n.information),
            imap::Error::Bad(b) => MailError::Auth(b.information),
            imap::Error::Validate(_) => MailError::Auth("user name or password contains invalid characters".into()),
            other => imap_err(other),
        })?;
        let caps = Caps::from_caps(&session.capabilities().map_err(imap_err)?);
        if caps.condstore {
            // Makes SELECT report HIGHESTMODSEQ. Harmless if unsupported.
            let _ = session.run_command_and_check_ok("ENABLE CONDSTORE");
        }
        let _ = session.take_all_unsolicited().count();
        log::debug!("IMAP connected to {} ({caps:?})", settings.imap.host);
        Ok(Self {
            session,
            budget,
            caps,
            folders: None,
            selected: None,
            last_used: Instant::now(),
        })
    }

    /// Sets how many bytes the next command may read.
    fn arm(&mut self, bytes: usize) -> &mut Session {
        self.budget.store(bytes, Ordering::Relaxed);
        &mut self.session
    }

    /// Drops buffered unsolicited responses (we re-read state when needed).
    pub fn drain(&mut self) {
        let _ = self.session.take_all_unsolicited().count();
    }

    pub fn noop(&mut self) -> MailResult<()> {
        self.arm(SMALL_BUDGET).noop().map_err(imap_err)
    }

    pub fn logout(mut self) {
        let _ = self.arm(SMALL_BUDGET).logout();
    }

    // ------------------------------------------------------------- folders

    pub fn folders(&mut self, refresh: bool) -> MailResult<&FolderList> {
        let stale = match &self.folders {
            Some((_, at)) => refresh || at.elapsed() > FOLDER_TTL,
            None => true,
        };
        if stale {
            let names = self.arm(SMALL_BUDGET).list(Some(""), Some("*")).map_err(imap_err)?;
            let raw: Vec<RawFolder> = names
                .iter()
                .filter(|n| {
                    let ok = validate_mailbox(n.name()).is_ok();
                    if !ok {
                        log::warn!("skipping folder with an unusable name");
                    }
                    ok
                })
                .map(|n| RawFolder {
                    name: n.name().to_string(),
                    delimiter: n.delimiter().map(str::to_string),
                    attributes: n.attributes().iter().map(attribute_name).collect(),
                })
                .collect();
            self.folders = Some((FolderList::classify(raw), Instant::now()));
        }
        Ok(&self.folders.as_ref().expect("just set").0)
    }

    /// The folder for `role`, creating `default_name` when the server has none.
    pub fn ensure_folder(&mut self, role: Role, default_name: &str) -> MailResult<String> {
        if let Some(f) = self.folders(false)?.by_role(role) {
            return Ok(f.name.clone());
        }
        if let Some(f) = self.folders(false)?.by_name(default_name) {
            return Ok(f.name.clone());
        }
        match self.arm(SMALL_BUDGET).create(default_name) {
            Ok(()) => {}
            // Someone else may have created it meanwhile.
            Err(imap::Error::No(_)) => {}
            Err(e) => return Err(imap_err(e)),
        }
        self.folders(true)?;
        Ok(default_name.to_string())
    }

    // ----------------------------------------------------------- selection

    /// Selects `name`, always asking the server for fresh state.
    pub fn select(&mut self, name: &str) -> MailResult<Selected> {
        validate_mailbox(name)?;
        self.selected = None;
        let mb = self.arm(SMALL_BUDGET).select(name).map_err(imap_err)?;
        let sel = selected_from(name, &mb)?;
        self.selected = Some(sel.clone());
        Ok(sel)
    }

    /// Selects `name` unless it already is.
    pub fn ensure_selected(&mut self, name: &str) -> MailResult<Selected> {
        match &self.selected {
            Some(s) if s.name == name => Ok(s.clone()),
            _ => self.select(name),
        }
    }

    /// Selects the message's folder and checks its UIDVALIDITY still holds.
    pub fn select_for(&mut self, r: &MessageRef) -> MailResult<Selected> {
        let sel = self.ensure_selected(&r.folder)?;
        if sel.uidvalidity != r.uidvalidity {
            return Err(MailError::NotFound);
        }
        Ok(sel)
    }

    pub fn status(&mut self, name: &str, items: &str) -> MailResult<ImapMailbox> {
        validate_mailbox(name)?;
        self.arm(SMALL_BUDGET).status(name, items).map_err(imap_err)
    }

    // ----------------------------------------------------------- commands

    /// `UID SEARCH <args>` in the selected mailbox, ascending.
    pub fn uid_search(&mut self, args: &str) -> MailResult<Vec<u32>> {
        let set = self.arm(SMALL_BUDGET).uid_search(args).map_err(imap_err)?;
        let mut uids: Vec<u32> = set.into_iter().collect();
        uids.sort_unstable();
        Ok(uids)
    }

    pub fn uid_fetch(&mut self, set: &str, query: &str, budget: usize) -> MailResult<imap::types::Fetches> {
        self.arm(budget).uid_fetch(set, query).map_err(imap_err)
    }

    pub fn uid_store(&mut self, uid: u32, change: &str) -> MailResult<()> {
        self.arm(SMALL_BUDGET)
            .uid_store(uid.to_string(), change)
            .map(drop)
            .map_err(imap_err)
    }

    /// Removes one message from the selected mailbox. Uses `UID EXPUNGE`
    /// when UIDPLUS is available; otherwise only sets `\Deleted` (a plain
    /// EXPUNGE could remove other clients' deleted messages too). Lists skip
    /// `\Deleted` messages, so the result looks the same.
    pub fn delete_selected(&mut self, uid: u32) -> MailResult<()> {
        self.uid_store(uid, "+FLAGS.SILENT (\\Deleted)")?;
        if self.caps.uidplus {
            self.arm(SMALL_BUDGET).uid_expunge(uid.to_string()).map_err(imap_err)?;
        }
        Ok(())
    }

    /// Moves a message (whose folder is selected) to `dest`.
    pub fn move_selected(&mut self, uid: u32, dest: &str) -> MailResult<()> {
        validate_mailbox(dest)?;
        if self.caps.mv {
            return self.arm(SMALL_BUDGET).uid_mv(uid.to_string(), dest).map_err(imap_err);
        }
        self.copy_selected(uid, dest)?;
        self.delete_selected(uid)
    }

    pub fn copy_selected(&mut self, uid: u32, dest: &str) -> MailResult<()> {
        // `uid_copy` sends the name verbatim, so quote it here.
        let quoted = quote_mailbox(dest)?;
        self.arm(SMALL_BUDGET).uid_copy(uid.to_string(), quoted).map_err(imap_err)
    }

    /// APPENDs a message. Returns `(uidvalidity, uid)` when the server
    /// reports it (UIDPLUS).
    pub fn append(&mut self, folder: &str, raw: &[u8], flags: &[Flag<'static>]) -> MailResult<Option<(u32, u32)>> {
        validate_mailbox(folder)?;
        // AppendCmd wraps the name in quotes without escaping it.
        let escaped = escape_quoted(folder)?;
        let appended = self
            .arm(SMALL_BUDGET)
            .append(&escaped, raw)
            .flags(flags.iter().cloned())
            .finish()
            .map_err(imap_err)?;
        let uid = appended.uids.as_deref().and_then(|u| match u.first() {
            Some(imap_proto::UidSetMember::Uid(uid)) => Some(*uid),
            Some(imap_proto::UidSetMember::UidRange(r)) => Some(*r.start()),
            None => None,
        });
        Ok(appended.uid_validity.zip(uid))
    }

    // ---------------------------------------------------------------- sync

    /// Fresh state of `name` for a sync token, including the newest-UID window.
    pub fn folder_state(&mut self, name: &str) -> MailResult<(FolderState, Vec<(u32, FlagState)>)> {
        let sel = self.select(name)?;
        let window = self.window(&sel)?;
        let with_bits = !(self.caps.condstore && sel.modseq > 0);
        let state = FolderState {
            folder: name.to_string(),
            uidvalidity: sel.uidvalidity,
            uidnext: sel.uidnext.unwrap_or_else(|| window.last().map_or(1, |(u, _)| u.saturating_add(1))),
            messages: sel.exists,
            modseq: sel.modseq,
            window: window
                .iter()
                .map(|(u, f)| (*u, with_bits.then_some(f.bits())))
                .collect(),
        };
        Ok((state, window))
    }

    /// UIDs and flags of the newest [`WINDOW`] messages of the selected mailbox.
    fn window(&mut self, sel: &Selected) -> MailResult<Vec<(u32, FlagState)>> {
        if sel.exists == 0 {
            return Ok(Vec::new());
        }
        let first = sel.exists.saturating_sub(WINDOW as u32 - 1).max(1);
        let fetches = self
            .arm(SMALL_BUDGET)
            .fetch(format!("{first}:*"), "(UID FLAGS)")
            .map_err(imap_err)?;
        let mut out: Vec<(u32, FlagState)> = fetches
            .iter()
            .filter_map(|f| Some((f.uid?, flag_state(f.flags()))))
            .collect();
        out.sort_unstable_by_key(|(u, _)| *u);
        out.dedup_by_key(|(u, _)| *u);
        if out.len() > WINDOW {
            out.drain(..out.len() - WINDOW);
        }
        Ok(out)
    }

    /// Of `uids`, those that still exist and are not `\Deleted`.
    pub fn existing(&mut self, uids: &[u32]) -> MailResult<HashSet<u32>> {
        if uids.is_empty() {
            return Ok(HashSet::new());
        }
        let found = self.uid_search(&format!("UID {} UNDELETED", uid_set(uids)))?;
        Ok(found.into_iter().filter(|u| uids.contains(u)).collect())
    }
}

fn selected_from(name: &str, mb: &ImapMailbox) -> MailResult<Selected> {
    let uidvalidity = mb
        .uid_validity
        .filter(|v| *v != 0)
        .ok_or_else(|| MailError::Parse("server did not report UIDVALIDITY".into()))?;
    Ok(Selected {
        name: name.to_string(),
        uidvalidity,
        uidnext: mb.uid_next.filter(|n| *n != 0),
        exists: mb.exists,
        modseq: mb.highest_mod_seq.unwrap_or(0),
    })
}

pub fn flag_state(flags: &[Flag<'_>]) -> FlagState {
    FlagState {
        seen: flags.contains(&Flag::Seen),
        flagged: flags.contains(&Flag::Flagged),
        draft: flags.contains(&Flag::Draft),
        deleted: flags.contains(&Flag::Deleted),
    }
}

fn attribute_name(a: &NameAttribute<'_>) -> String {
    match a {
        NameAttribute::NoInferiors => "\\Noinferiors".into(),
        NameAttribute::NoSelect => "\\Noselect".into(),
        NameAttribute::Marked => "\\Marked".into(),
        NameAttribute::Unmarked => "\\Unmarked".into(),
        NameAttribute::All => "\\All".into(),
        NameAttribute::Archive => "\\Archive".into(),
        NameAttribute::Drafts => "\\Drafts".into(),
        NameAttribute::Flagged => "\\Flagged".into(),
        NameAttribute::Junk => "\\Junk".into(),
        NameAttribute::Sent => "\\Sent".into(),
        NameAttribute::Trash => "\\Trash".into(),
        NameAttribute::Extension(s) => s.to_string(),
        #[allow(unreachable_patterns)]
        _ => String::new(),
    }
}
