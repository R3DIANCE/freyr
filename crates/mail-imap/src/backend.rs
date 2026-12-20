//! [`ImapBackend`]: the [`MailBackend`] implementation over IMAP + SMTP.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fmt,
    sync::Mutex,
    time::{Duration, Instant},
};

use imap::types::Flag;
use lettre::{address::Envelope, Address, Transport};
use mail_core::{
    is_valid_address, labels, DraftRef, Label, MailBackend, MailError, MailResult, Mailbox, MessageBody,
    MessageSummary, OutgoingMessage, Page, Profile, ProviderKind, ServerSettings, Changes,
};

use crate::{
    folders::{summary_labels, FolderList, Role},
    ids::{MessageRef, PageToken},
    net,
    presets,
    query::{validate_host, validate_port, SearchQuery},
    session::{flag_state, Conn, MAX_MESSAGE_BYTES, SMALL_BUDGET},
    sync::{FolderState, SyncToken, MAX_FOLDERS},
};

/// Send a NOOP before using a connection idle this long.
const IDLE_CHECK: Duration = Duration::from_secs(4 * 60);
const MAX_PAGE: u32 = 500;
/// Messages per `UID FETCH` in [`MailBackend::metadata`].
const FETCH_CHUNK: usize = 100;
/// Bytes of body text fetched for the list snippet.
const SNIPPET_BYTES: usize = 6 * 1024;
const SNIPPET_CHARS: usize = 200;
/// Most ids reported per folder and kind in one [`MailBackend::changes`] call.
const MAX_CHANGES_PER_FOLDER: usize = 2000;
const HEADER_FIELDS: &str =
    "FROM TO CC SUBJECT MESSAGE-ID REFERENCES IN-REPLY-TO DATE CONTENT-TYPE CONTENT-TRANSFER-ENCODING MIME-VERSION";

/// Checks host names and ports before anything connects.
pub fn validate_settings(settings: &ServerSettings) -> MailResult<()> {
    validate_host(&settings.imap.host)?;
    validate_port(settings.imap.port)?;
    validate_host(&settings.smtp.host)?;
    validate_port(settings.smtp.port)?;
    if settings.username.trim().is_empty() || settings.username.contains(['\r', '\n', '\0']) {
        return Err(MailError::Config("invalid user name".into()));
    }
    Ok(())
}

/// A generic IMAP + SMTP account. `Send + Sync`; share it in an `Arc`.
///
/// One authenticated IMAP connection is kept behind a mutex and reused; it
/// is checked with NOOP after a long idle period and re-opened once when a
/// read-only command fails with a network error. SMTP connections are opened
/// per message.
pub struct ImapBackend {
    settings: ServerSettings,
    email: String,
    password: String,
    /// The SMTP server files sent mail itself (Gmail, Proton Bridge).
    saves_sent: bool,
    conn: Mutex<Option<Conn>>,
}

impl fmt::Debug for ImapBackend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImapBackend")
            .field("email", &self.email)
            .field("settings", &self.settings)
            .field("password", &"<redacted>")
            .finish_non_exhaustive()
    }
}

impl Drop for ImapBackend {
    fn drop(&mut self) {
        if let Some(conn) = self.conn.get_mut().ok().and_then(Option::take) {
            conn.logout();
        }
    }
}

impl ImapBackend {
    /// A backend for an account restored from the keychain. Connects lazily.
    pub fn new(settings: ServerSettings, email: String, password: String) -> Self {
        let saves_sent = presets::saves_sent_for_host(&settings.smtp.host);
        Self {
            settings,
            email,
            password,
            saves_sent,
            conn: Mutex::new(None),
        }
    }

    /// Signs in: logs in to IMAP (and reads the initial sync state), then
    /// checks the SMTP login with a connect + AUTH + NOOP, sending nothing.
    pub fn connect(settings: ServerSettings, email: String, password: String) -> MailResult<(Self, Profile)> {
        validate_settings(&settings)?;
        if !is_valid_address(&email) {
            return Err(MailError::Config("invalid e-mail address".into()));
        }
        let backend = Self::new(settings, email, password);
        let profile = backend.profile()?;
        let smtp = net::smtp_transport(&backend.settings.smtp, &backend.settings.username, &backend.password)?;
        match smtp.test_connection() {
            Ok(true) => {}
            Ok(false) => return Err(MailError::Network("SMTP server did not respond".into())),
            Err(e) => return Err(net::smtp_error(e)),
        }
        Ok((backend, profile))
    }

    /// Runs `f` on the shared connection, opening it if needed. On a network
    /// error the connection is dropped; with `retry` the call is repeated
    /// once on a fresh connection (only for commands safe to repeat).
    fn with_conn<T>(&self, retry: bool, mut f: impl FnMut(&mut Conn) -> MailResult<T>) -> MailResult<T> {
        let mut guard = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut attempt = 0;
        loop {
            attempt += 1;
            if let Some(conn) = guard.as_mut() {
                if conn.last_used.elapsed() > IDLE_CHECK && conn.noop().is_err() {
                    *guard = None;
                }
            }
            let conn = match guard.as_mut() {
                Some(c) => c,
                None => guard.insert(Conn::open(&self.settings, &self.password)?),
            };
            let result = f(conn);
            match result {
                Err(MailError::Network(msg)) => {
                    *guard = None;
                    if retry && attempt == 1 {
                        log::info!("IMAP connection failed ({msg}); reconnecting");
                        continue;
                    }
                    return Err(MailError::Network(msg));
                }
                other => {
                    if let Some(c) = guard.as_mut() {
                        c.last_used = Instant::now();
                        c.drain();
                    }
                    return other;
                }
            }
        }
    }

    // ----------------------------------------------------------- listing

    fn list_in(conn: &mut Conn, mailbox: &Mailbox, page: Option<&str>, page_size: u32) -> MailResult<Page> {
        let size = page_size.clamp(1, MAX_PAGE) as usize;
        let caps = conn.caps;
        let folders = conn.folders(false)?.clone();
        let role_folder = |role: Role| folders.by_role(role).map(|f| f.name.clone());
        let all_or_inbox = role_folder(Role::All).unwrap_or_else(|| "INBOX".into());
        let (folder, query) = match mailbox {
            Mailbox::Inbox => ("INBOX".to_string(), None),
            Mailbox::Sent => (role_folder(Role::Sent).ok_or(MailError::NotFound)?, None),
            Mailbox::Drafts => (role_folder(Role::Drafts).ok_or(MailError::NotFound)?, None),
            Mailbox::Spam => (role_folder(Role::Junk).ok_or(MailError::NotFound)?, None),
            Mailbox::Trash => (role_folder(Role::Trash).ok_or(MailError::NotFound)?, None),
            Mailbox::AllMail => (
                role_folder(Role::All)
                    .or_else(|| role_folder(Role::Archive))
                    .unwrap_or_else(|| "INBOX".into()),
                None,
            ),
            Mailbox::Starred => (all_or_inbox, Some(SearchQuery::keys("FLAGGED"))),
            Mailbox::Search(q) => (all_or_inbox, Some(SearchQuery::text(q, caps.literals, caps.gmail)?)),
            Mailbox::Label(id) => {
                let known = folders.by_name(id).is_some_and(|f| f.selectable)
                    || conn.folders(true)?.by_name(id).is_some_and(|f| f.selectable);
                if !known {
                    return Err(MailError::NotFound);
                }
                (id.clone(), None)
            }
        };

        let sel = conn.select(&folder)?;
        let before = match page {
            Some(token) => {
                let t = PageToken::decode(token)?;
                if t.uidvalidity != sel.uidvalidity {
                    return Err(MailError::SyncExpired);
                }
                t.before
            }
            None => sel.uidnext.unwrap_or(u32::MAX),
        };
        if before <= 1 || sel.exists == 0 {
            return Ok(Page::default());
        }

        let mut found: Vec<u32>;
        let exhausted;
        match (&query, sel.uidnext) {
            // Plain listing: search growing UID windows below `before`, so a
            // large mailbox never returns all of its UIDs at once.
            (None, Some(_)) => {
                found = Vec::new();
                let mut hi = before - 1;
                let mut span = (size as u32).saturating_mul(2).saturating_add(16);
                loop {
                    let lo = hi.saturating_sub(span - 1).max(1);
                    let mut uids = conn.uid_search(&format!("UID {lo}:{hi} UNDELETED"))?;
                    uids.retain(|u| (lo..=hi).contains(u));
                    found.extend(uids);
                    if lo == 1 {
                        exhausted = true;
                        break;
                    }
                    if found.len() > size {
                        exhausted = false;
                        break;
                    }
                    hi = lo - 1;
                    span = span.saturating_mul(4);
                }
            }
            _ => {
                let q = query.unwrap_or_else(|| SearchQuery::keys("ALL"));
                let prefix = format!("UID 1:{} UNDELETED", before - 1);
                found = conn.uid_search(&q.render(&prefix))?;
                found.retain(|u| *u < before);
                exhausted = true;
            }
        }
        found.sort_unstable_by(|a, b| b.cmp(a));
        found.dedup();
        let more = found.len() > size || !exhausted;
        found.truncate(size);
        let next_page = match found.last() {
            Some(&last) if more && last > 1 => Some(
                PageToken {
                    uidvalidity: sel.uidvalidity,
                    before: last,
                }
                .encode(),
            ),
            _ => None,
        };
        Ok(Page {
            ids: found
                .into_iter()
                .map(|uid| MessageRef::new(folder.clone(), sel.uidvalidity, uid).encode())
                .collect(),
            next_page,
        })
    }

    // ---------------------------------------------------------- metadata

    fn metadata_in(conn: &mut Conn, refs: &[(usize, MessageRef)], out: &mut [Option<MailResult<MessageSummary>>]) -> MailResult<()> {
        let mut by_folder: BTreeMap<&str, Vec<&(usize, MessageRef)>> = BTreeMap::new();
        for item in refs {
            by_folder.entry(item.1.folder.as_str()).or_default().push(item);
        }
        let folders = conn.folders(false)?.clone();
        let gmail = conn.caps.gmail;
        for (folder, items) in by_folder {
            let sel = match conn.ensure_selected(folder) {
                Ok(s) => s,
                Err(MailError::Network(m)) => return Err(MailError::Network(m)),
                Err(e) => {
                    log::debug!("cannot open folder for metadata: {e}");
                    for (i, _) in items {
                        out[*i] = Some(Err(MailError::NotFound));
                    }
                    continue;
                }
            };
            let role = folders.role_of(folder);
            let wanted: Vec<&(usize, MessageRef)> = items
                .into_iter()
                .filter(|(i, r)| {
                    let ok = r.uidvalidity == sel.uidvalidity;
                    if !ok {
                        out[*i] = Some(Err(MailError::NotFound));
                    }
                    ok
                })
                .collect();
            let query = format!(
                "(UID FLAGS INTERNALDATE BODY.PEEK[HEADER.FIELDS ({HEADER_FIELDS})] BODY.PEEK[TEXT]<0.{SNIPPET_BYTES}>{})",
                if gmail { " X-GM-LABELS" } else { "" }
            );
            for chunk in wanted.chunks(FETCH_CHUNK) {
                let uids: Vec<u32> = chunk.iter().map(|(_, r)| r.uid).collect();
                let fetches = conn.uid_fetch(&crate::query::uid_set(&uids), &query, SMALL_BUDGET)?;
                let mut got: HashMap<u32, MessageSummary> = HashMap::new();
                for f in fetches.iter() {
                    let Some(uid) = f.uid else { continue };
                    if !uids.contains(&uid) || got.contains_key(&uid) {
                        continue;
                    }
                    let gm: Option<Vec<String>> = f.gmail_labels().map(|l| l.map(str::to_string).collect());
                    let id = MessageRef::new(folder, sel.uidvalidity, uid).encode();
                    got.insert(
                        uid,
                        summary(
                            id,
                            folder,
                            role,
                            flag_state(f.flags()),
                            f.header().unwrap_or_default(),
                            f.text(),
                            f.internal_date().map(|d| d.timestamp_millis()),
                            gm.as_deref(),
                        ),
                    );
                }
                for (i, r) in chunk {
                    out[*i] = Some(got.remove(&r.uid).ok_or(MailError::NotFound));
                }
            }
        }
        Ok(())
    }

    // -------------------------------------------------------------- sync

    /// INBOX and the special folders, in a fixed order.
    fn tracked(folders: &FolderList) -> Vec<String> {
        let mut out = vec!["INBOX".to_string()];
        for role in [Role::Sent, Role::Drafts, Role::Junk, Role::Trash, Role::Archive, Role::All] {
            if let Some(f) = folders.by_role(role) {
                if !out.contains(&f.name) {
                    out.push(f.name.clone());
                }
            }
        }
        out.truncate(MAX_FOLDERS);
        out
    }

    fn snapshot(conn: &mut Conn) -> MailResult<SyncToken> {
        let folders = conn.folders(true)?.clone();
        let mut token = SyncToken::default();
        for name in Self::tracked(&folders) {
            token.folders.push(conn.folder_state(&name)?.0);
        }
        Ok(token)
    }

    fn changes_in(conn: &mut Conn, old: &SyncToken) -> MailResult<Changes> {
        let folders = conn.folders(true)?.clone();
        let mut changed: Vec<String> = Vec::new();
        let mut deleted: Vec<String> = Vec::new();
        let mut token = SyncToken::default();
        for name in Self::tracked(&folders) {
            let Some(prev) = old.get(&name) else {
                // Newly tracked folder: start from its current state.
                token.folders.push(conn.folder_state(&name)?.0);
                continue;
            };
            let (state, ch, del) = Self::folder_delta(conn, prev)?;
            let id = |uid: u32| MessageRef::new(name.clone(), state.uidvalidity, uid).encode();
            changed.extend(ch.into_iter().map(id));
            deleted.extend(del.into_iter().map(id));
            token.folders.push(state);
        }
        let gone: HashSet<&String> = deleted.iter().collect();
        let mut seen = HashSet::new();
        let changed: Vec<String> = changed
            .iter()
            .filter(|id| !gone.contains(id) && seen.insert((*id).clone()))
            .cloned()
            .collect();
        Ok(Changes {
            sync_token: token.encode(),
            changed,
            deleted,
        })
    }

    /// Changed and expunged UIDs of one folder since `prev`, plus its new state.
    fn folder_delta(conn: &mut Conn, prev: &FolderState) -> MailResult<(FolderState, Vec<u32>, Vec<u32>)> {
        let condstore = conn.caps.condstore && prev.modseq > 0;
        if condstore {
            // Cheap check first: nothing new, nothing removed, no flag change.
            let st = conn.status(&prev.folder, "(UIDNEXT UIDVALIDITY MESSAGES HIGHESTMODSEQ)")?;
            if st.uid_validity == Some(prev.uidvalidity)
                && st.uid_next == Some(prev.uidnext)
                && st.exists == prev.messages
                && st.highest_mod_seq == Some(prev.modseq)
            {
                return Ok((prev.clone(), Vec::new(), Vec::new()));
            }
        }
        let (state, window) = conn.folder_state(&prev.folder)?;
        if state.uidvalidity != prev.uidvalidity {
            return Err(MailError::SyncExpired);
        }
        let mut changed: Vec<u32> = Vec::new();
        let mut deleted: Vec<u32> = Vec::new();

        // New messages.
        if state.uidnext > prev.uidnext {
            let mut new = conn.uid_search(&format!("UID {}:* UNDELETED", prev.uidnext.max(1)))?;
            new.retain(|u| *u >= prev.uidnext);
            if new.len() > MAX_CHANGES_PER_FOLDER {
                new.drain(..new.len() - MAX_CHANGES_PER_FOLDER);
            }
            changed.extend(new);
        }

        // Flag changes on older messages.
        if condstore && state.modseq != prev.modseq && prev.uidnext > 1 {
            let fetches = conn.uid_fetch(
                &format!("1:{}", prev.uidnext - 1),
                &format!("(UID FLAGS) (CHANGEDSINCE {})", prev.modseq),
                SMALL_BUDGET,
            )?;
            let mut flagged: Vec<(u32, bool)> = fetches
                .iter()
                .filter_map(|f| Some((f.uid?, f.flags().contains(&Flag::Deleted))))
                .filter(|(u, _)| *u < prev.uidnext)
                .collect();
            if flagged.len() > MAX_CHANGES_PER_FOLDER {
                flagged.drain(..flagged.len() - MAX_CHANGES_PER_FOLDER);
            }
            for (uid, is_deleted) in flagged {
                if is_deleted {
                    deleted.push(uid);
                } else {
                    changed.push(uid);
                }
            }
        }

        // Window comparison: expunges (always) and flag changes (no CONDSTORE).
        let current: HashMap<u32, crate::folders::FlagState> = window.into_iter().collect();
        let mut missing = Vec::new();
        for (uid, bits) in &prev.window {
            match current.get(uid) {
                Some(flags) if flags.deleted => deleted.push(*uid),
                Some(flags) => {
                    if bits.is_some_and(|b| b != flags.bits()) {
                        changed.push(*uid);
                    }
                }
                None => missing.push(*uid),
            }
        }
        if !missing.is_empty() {
            let still = conn.existing(&missing)?;
            deleted.extend(missing.into_iter().filter(|u| !still.contains(u)));
        }
        changed.sort_unstable();
        changed.dedup();
        deleted.sort_unstable();
        deleted.dedup();
        Ok((state, changed, deleted))
    }

    // ------------------------------------------------------------ modify

    fn modify_in(conn: &mut Conn, r: &MessageRef, add: &[&str], remove: &[&str]) -> MailResult<()> {
        conn.select_for(r)?;
        let mut folders = conn.folders(false)?.clone();
        let current = folders.role_of(&r.folder);
        let has = |set: &[&str], l: &str| set.contains(&l);

        // Flags first, while the message is still where the id says.
        let mut plus = Vec::new();
        let mut minus = Vec::new();
        if has(add, labels::UNREAD) {
            minus.push("\\Seen");
        }
        if has(remove, labels::UNREAD) {
            plus.push("\\Seen");
        }
        if has(add, labels::STARRED) {
            plus.push("\\Flagged");
        }
        if has(remove, labels::STARRED) {
            minus.push("\\Flagged");
        }
        if !plus.is_empty() {
            conn.uid_store(r.uid, &format!("+FLAGS.SILENT ({})", plus.join(" ")))?;
        }
        if !minus.is_empty() {
            conn.uid_store(r.uid, &format!("-FLAGS.SILENT ({})", minus.join(" ")))?;
        }

        // Then at most one folder change.
        let is_system = |l: &str| {
            [labels::INBOX, labels::UNREAD, labels::STARRED, labels::SENT, labels::DRAFT, labels::SPAM, labels::TRASH]
                .contains(&l)
        };
        let current_label = match current {
            Some(role) => role.label().map(str::to_string),
            None => Some(r.folder.clone()),
        };
        let leaving_current = current_label.as_deref().is_some_and(|l| has(remove, l));
        let user_add = add.iter().find(|l| !is_system(l) && **l != r.folder).copied();
        if let Some(l) = user_add {
            if folders.by_name(l).is_none() {
                folders = conn.folders(true)?.clone();
            }
            if !folders.by_name(l).is_some_and(|f| f.selectable && f.role.is_none()) {
                return Err(MailError::Invalid("unknown folder".into()));
            }
        }

        enum Action {
            Move(String),
            Copy(String),
        }
        let action = if has(add, labels::TRASH) {
            Some(Action::Move(conn.ensure_folder(Role::Trash, "Trash")?))
        } else if has(add, labels::SPAM) {
            Some(Action::Move(conn.ensure_folder(Role::Junk, "Junk")?))
        } else if has(add, labels::INBOX) {
            Some(Action::Move("INBOX".into()))
        } else if let Some(l) = user_add {
            // A folder can't hold a message twice; copying keeps it where it
            // is too (on Gmail that is exactly "add label").
            Some(if leaving_current { Action::Move(l.into()) } else { Action::Copy(l.into()) })
        } else if (has(remove, labels::TRASH) && current == Some(Role::Trash))
            || (has(remove, labels::SPAM) && current == Some(Role::Junk))
        {
            Some(Action::Move("INBOX".into()))
        } else if leaving_current && matches!(current, Some(Role::Inbox) | None) {
            Some(Action::Move(Self::archive_folder(conn)?))
        } else {
            None
        };
        match action {
            Some(Action::Move(dest)) if dest != r.folder => conn.move_selected(r.uid, &dest),
            Some(Action::Copy(dest)) if dest != r.folder => conn.copy_selected(r.uid, &dest),
            _ => Ok(()),
        }
    }

    /// `\Archive`, else Gmail's `\All`, else an "Archive" folder (created if missing).
    fn archive_folder(conn: &mut Conn) -> MailResult<String> {
        let folders = conn.folders(false)?;
        if let Some(f) = folders.by_role(Role::Archive).or_else(|| folders.by_role(Role::All)) {
            return Ok(f.name.clone());
        }
        conn.ensure_folder(Role::Archive, "Archive")
    }

    /// Deletes a draft by id; refuses messages outside the Drafts folder.
    fn delete_draft_in(conn: &mut Conn, r: &MessageRef) -> MailResult<()> {
        if conn.folders(false)?.role_of(&r.folder) != Some(Role::Drafts) {
            return Err(MailError::Invalid("not a draft".into()));
        }
        conn.select_for(r)?;
        conn.delete_selected(r.uid)
    }
}

#[allow(clippy::too_many_arguments)]
fn summary(
    id: String,
    folder: &str,
    role: Option<Role>,
    flags: crate::folders::FlagState,
    header: &[u8],
    text: Option<&[u8]>,
    internal_date_ms: Option<i64>,
    gmail_labels: Option<&[String]>,
) -> MessageSummary {
    let h = mail_mime::parse_raw_headers(header);
    let snippet = text.map(|t| snippet(header, t)).unwrap_or_default();
    let thread_id = h
        .references
        .first()
        .cloned()
        .or_else(|| h.message_id.clone())
        .unwrap_or_else(|| id.clone());
    MessageSummary {
        thread_id,
        from_name: h.from_name,
        from_addr: h.from_addr,
        to: h.to,
        cc: h.cc,
        subject: h.subject,
        snippet,
        date_ms: internal_date_ms.unwrap_or(0),
        labels: summary_labels(folder, role, flags, gmail_labels),
        message_id: h.message_id,
        references: h.references,
        id,
    }
}

/// Plain-text preview from the MIME headers plus the first bytes of the body:
/// mail-parser decodes it (transfer encodings, HTML to text), then whitespace
/// is collapsed and the result cut to [`SNIPPET_CHARS`].
pub(crate) fn snippet(header: &[u8], text: &[u8]) -> String {
    let mut raw = Vec::with_capacity(header.len() + text.len() + 4);
    raw.extend_from_slice(header);
    if !(raw.ends_with(b"\r\n\r\n") || raw.ends_with(b"\n\n")) {
        raw.extend_from_slice(if raw.is_empty() { b"\r\n" } else { b"\r\n\r\n" });
    }
    raw.extend_from_slice(text);
    let body = mail_mime::parse_body(&raw).map(|b| b.text).unwrap_or_default();
    let mut out = String::new();
    for word in body.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
        if out.chars().count() >= SNIPPET_CHARS {
            break;
        }
    }
    let mut s: String = out.chars().take(SNIPPET_CHARS).collect();
    if out.chars().count() > SNIPPET_CHARS {
        s.push('…');
    }
    s
}

fn envelope(from: &str, msg: &OutgoingMessage) -> MailResult<Envelope> {
    let parse = |a: &str| -> MailResult<Address> {
        if !is_valid_address(a) {
            return Err(MailError::Invalid(format!("“{a}” is not a valid address")));
        }
        a.parse().map_err(|_| MailError::Invalid(format!("“{a}” is not a valid address")))
    };
    let rcpts = msg.to.iter().chain(&msg.cc).map(|a| parse(a.trim())).collect::<MailResult<Vec<_>>>()?;
    if rcpts.is_empty() {
        return Err(MailError::Invalid("add at least one recipient".into()));
    }
    Envelope::new(Some(parse(from)?), rcpts).map_err(|e| MailError::Invalid(e.to_string()))
}

impl MailBackend for ImapBackend {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Imap
    }

    fn email(&self) -> &str {
        &self.email
    }

    fn profile(&self) -> MailResult<Profile> {
        let token = self.with_conn(true, Self::snapshot)?;
        Ok(Profile {
            email: self.email.clone(),
            display_name: None,
            sync_token: token.encode(),
        })
    }

    fn labels(&self) -> MailResult<Vec<Label>> {
        self.with_conn(true, |c| Ok(c.folders(false)?.user_labels()))
    }

    fn inbox_unread(&self) -> MailResult<u64> {
        self.with_conn(true, |c| {
            let st = c.status("INBOX", "(UNSEEN)")?;
            match st.unseen {
                Some(n) => Ok(u64::from(n)),
                None => {
                    c.select("INBOX")?;
                    Ok(c.uid_search("UNSEEN UNDELETED")?.len() as u64)
                }
            }
        })
    }

    fn list(&self, mailbox: &Mailbox, page: Option<&str>, page_size: u32) -> MailResult<Page> {
        let result = self.with_conn(true, |c| Self::list_in(c, mailbox, page, page_size));
        match (mailbox, result) {
            // A missing special folder (e.g. no Junk) is just an empty list.
            (Mailbox::Sent | Mailbox::Drafts | Mailbox::Spam | Mailbox::Trash, Err(MailError::NotFound)) => {
                Ok(Page::default())
            }
            (_, r) => r,
        }
    }

    fn metadata(&self, ids: &[String]) -> Vec<(String, MailResult<MessageSummary>)> {
        let mut out: Vec<Option<MailResult<MessageSummary>>> = ids.iter().map(|_| None).collect();
        let mut refs = Vec::new();
        for (i, id) in ids.iter().enumerate() {
            match MessageRef::decode(id) {
                Ok(r) => refs.push((i, r)),
                Err(e) => out[i] = Some(Err(e)),
            }
        }
        if !refs.is_empty() {
            let res = self.with_conn(true, |c| {
                let mut tmp: Vec<Option<MailResult<MessageSummary>>> = ids.iter().map(|_| None).collect();
                Self::metadata_in(c, &refs, &mut tmp)?;
                Ok(tmp)
            });
            match res {
                Ok(tmp) => {
                    for (slot, value) in out.iter_mut().zip(tmp) {
                        if value.is_some() {
                            *slot = value;
                        }
                    }
                }
                Err(e) => {
                    let msg = e.to_string();
                    for (i, _) in &refs {
                        out[*i] = Some(Err(match &e {
                            MailError::Auth(m) => MailError::Auth(m.clone()),
                            _ => MailError::Network(msg.clone()),
                        }));
                    }
                }
            }
        }
        ids.iter()
            .cloned()
            .zip(out)
            .map(|(id, r)| (id, r.unwrap_or(Err(MailError::NotFound))))
            .collect()
    }

    fn body(&self, id: &str) -> MailResult<MessageBody> {
        let r = MessageRef::decode(id)?;
        let raw = self.with_conn(true, |c| {
            c.select_for(&r)?;
            let set = r.uid.to_string();
            let size = c
                .uid_fetch(&set, "(UID RFC822.SIZE)", SMALL_BUDGET)?
                .iter()
                .find(|f| f.uid == Some(r.uid))
                .map(|f| f.size.unwrap_or(0) as usize)
                .ok_or(MailError::NotFound)?;
            if size > MAX_MESSAGE_BYTES {
                return Err(MailError::Invalid(format!(
                    "message is too large to open ({} MB)",
                    size / (1024 * 1024)
                )));
            }
            let budget = size.saturating_add(size / 8).saturating_add(256 * 1024);
            let fetches = c.uid_fetch(&set, "(UID BODY.PEEK[])", budget)?;
            let raw = fetches
                .iter()
                .find(|f| f.uid == Some(r.uid))
                .and_then(|f| f.body().map(<[u8]>::to_vec))
                .ok_or(MailError::NotFound)?;
            Ok(raw)
        })?;
        mail_mime::parse_body(&raw)
    }

    fn changes(&self, sync_token: &str) -> MailResult<Changes> {
        let old = SyncToken::decode(sync_token)?;
        self.with_conn(true, |c| Self::changes_in(c, &old))
    }

    fn modify(&self, id: &str, add: &[&str], remove: &[&str]) -> MailResult<()> {
        let r = MessageRef::decode(id)?;
        for l in add.iter().chain(remove) {
            crate::query::reject_controls(l, "label")?;
        }
        // Not retried: a move may have happened before the connection broke.
        self.with_conn(false, |c| Self::modify_in(c, &r, add, remove))
    }

    fn send(&self, msg: &OutgoingMessage) -> MailResult<()> {
        let env = envelope(&self.email, msg)?;
        let raw = mail_mime::build_raw(&self.email, msg)?;
        let smtp = net::smtp_transport(&self.settings.smtp, &self.settings.username, &self.password)?;
        smtp.send_raw(&env, &raw).map_err(net::smtp_error)?;
        if self.saves_sent {
            return Ok(());
        }
        // The message is out; failing to file a copy must not look like a failed send.
        let saved = self.with_conn(false, |c| {
            if c.caps.gmail {
                return Ok(()); // Gmail files SMTP mail in Sent itself.
            }
            let sent = c.ensure_folder(Role::Sent, "Sent")?;
            c.append(&sent, &raw, &[Flag::Seen]).map(drop)
        });
        if let Err(e) = saved {
            log::warn!("message sent, but saving a copy to Sent failed: {e}");
        }
        Ok(())
    }

    fn save_draft(&self, draft: Option<&str>, source_message: Option<&str>, msg: &OutgoingMessage) -> MailResult<DraftRef> {
        let raw = mail_mime::build_raw(&self.email, msg)?;
        let message_id = mail_mime::parse_raw_headers(&raw).message_id;
        let old: Vec<MessageRef> = [draft, source_message]
            .into_iter()
            .flatten()
            .filter_map(|id| MessageRef::decode(id).ok())
            .collect();
        self.with_conn(false, |c| {
            let drafts = c.ensure_folder(Role::Drafts, "Drafts")?;
            let new = match c.append(&drafts, &raw, &[Flag::Draft, Flag::Seen])? {
                Some((uidvalidity, uid)) => MessageRef::new(drafts.clone(), uidvalidity, uid),
                None => {
                    // No UIDPLUS: find the copy by its Message-ID.
                    let mid = message_id.as_deref().ok_or_else(|| MailError::Parse("draft has no Message-ID".into()))?;
                    let sel = c.select(&drafts)?;
                    let q = format!("HEADER Message-ID {}", crate::query::quote(mid.trim_matches(['<', '>']))?);
                    let uid = *c
                        .uid_search(&q)?
                        .last()
                        .ok_or_else(|| MailError::Parse("saved draft not found".into()))?;
                    MessageRef::new(drafts.clone(), sel.uidvalidity, uid)
                }
            };
            // Only now remove the previous version, so a failure never loses the draft.
            for r in old.iter().filter(|r| **r != new) {
                match Self::delete_draft_in(c, r) {
                    Ok(()) | Err(MailError::NotFound) | Err(MailError::Invalid(_)) => {}
                    Err(e) => log::warn!("could not remove the previous draft: {e}"),
                }
            }
            let id = new.encode();
            Ok(DraftRef {
                draft_id: id.clone(),
                message_id: id,
            })
        })
    }

    fn delete_draft(&self, draft: Option<&str>, source_message: Option<&str>) -> MailResult<()> {
        let mut refs: Vec<MessageRef> = Vec::new();
        for id in [draft, source_message].into_iter().flatten() {
            let r = MessageRef::decode(id)?;
            if !refs.contains(&r) {
                refs.push(r);
            }
        }
        self.with_conn(false, |c| {
            for r in &refs {
                match Self::delete_draft_in(c, r) {
                    Ok(()) | Err(MailError::NotFound) => {}
                    Err(e) => return Err(e),
                }
            }
            Ok(())
        })
    }

    fn secret(&self) -> &str {
        &self.password
    }

    fn server_settings(&self) -> Option<ServerSettings> {
        Some(self.settings.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snippet_is_clean_text() {
        let header = b"Content-Type: multipart/alternative; boundary=\"b1\"\r\nMIME-Version: 1.0\r\n\r\n";
        let text = b"--b1\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nHello   Gr=C3=BC=C3=9Fe\r\nsecond line\r\n--b1\r\nContent-Type: text/html\r\n\r\n<p>Hello</p>\r\n--b1--\r\n";
        let s = snippet(header, text);
        assert_eq!(s, "Hello Grüße second line");

        let html_header = b"Content-Type: text/html; charset=utf-8\r\n\r\n";
        let s = snippet(html_header, b"<html><body><p>Hi <b>there</b></p><img src=\"https://t.example/x.gif\">");
        assert!(s.contains("Hi") && s.contains("there") && !s.contains('<') && !s.contains("t.example"), "{s}");

        // Truncated base64 body still yields text, never raw MIME.
        let b64_header = b"Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\n";
        let s = snippet(b64_header, b"SGVsbG8gd29ybGQsIHRoaXMgaXMgYSB0ZXN0");
        assert!(s.starts_with("Hello world"), "{s}");

        let long = "word ".repeat(200);
        let s = snippet(b"Content-Type: text/plain\r\n\r\n", long.as_bytes());
        assert_eq!(s.chars().count(), SNIPPET_CHARS + 1);
    }

    #[test]
    fn envelope_from_to_and_cc() {
        let msg = OutgoingMessage {
            to: vec!["a@b.co".into()],
            cc: vec!["c@d.co".into()],
            ..Default::default()
        };
        let env = envelope("me@x.co", &msg).unwrap();
        assert_eq!(env.to().len(), 2);
        assert!(envelope("me@x.co", &OutgoingMessage::default()).is_err());
        let bad = OutgoingMessage {
            to: vec!["a@b.co\r\nRCPT TO:<x@y.z>".into()],
            ..Default::default()
        };
        assert!(envelope("me@x.co", &bad).is_err());
    }

    #[test]
    fn debug_redacts_password() {
        let settings = ServerSettings {
            imap: presets::by_id("fastmail").unwrap().imap.to_endpoint(),
            smtp: presets::by_id("fastmail").unwrap().smtp.to_endpoint(),
            username: "me@fastmail.com".into(),
        };
        let b = ImapBackend::new(settings, "me@fastmail.com".into(), "hunter2-secret".into());
        let dbg = format!("{b:?}");
        assert!(!dbg.contains("hunter2"), "{dbg}");
        assert_eq!(b.secret(), "hunter2-secret");
        assert_eq!(b.kind(), ProviderKind::Imap);
        assert!(b.server_settings().is_some());
    }

    #[test]
    fn settings_validation() {
        let mut s = ServerSettings {
            imap: presets::by_id("icloud").unwrap().imap.to_endpoint(),
            smtp: presets::by_id("icloud").unwrap().smtp.to_endpoint(),
            username: "me@icloud.com".into(),
        };
        assert!(validate_settings(&s).is_ok());
        s.imap.host = "imaps://imap.mail.me.com".into();
        assert!(matches!(validate_settings(&s), Err(MailError::Config(_))));
        s.imap.host = "imap.mail.me.com".into();
        s.smtp.port = 0;
        assert!(validate_settings(&s).is_err());
    }
}
