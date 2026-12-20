//! Folder roles: RFC 6154 SPECIAL-USE attributes first, well-known names as a
//! fallback, and the mapping between folders, flags and labels.

use std::collections::BTreeSet;

use mail_core::{labels, Label};

use crate::utf7;

/// What a folder is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Role {
    Inbox,
    Sent,
    Drafts,
    Junk,
    Trash,
    Archive,
    All,
    Flagged,
}

impl Role {
    /// The system label a message in this folder carries, if any. Archive,
    /// All and Flagged are views, not labels.
    pub fn label(self) -> Option<&'static str> {
        match self {
            Role::Inbox => Some(labels::INBOX),
            Role::Sent => Some(labels::SENT),
            Role::Drafts => Some(labels::DRAFT),
            Role::Junk => Some(labels::SPAM),
            Role::Trash => Some(labels::TRASH),
            Role::Archive | Role::All | Role::Flagged => None,
        }
    }

    fn from_attribute(attr: &str) -> Option<Role> {
        Some(match attr.to_ascii_lowercase().as_str() {
            "\\sent" => Role::Sent,
            "\\drafts" => Role::Drafts,
            "\\junk" => Role::Junk,
            "\\trash" => Role::Trash,
            "\\archive" => Role::Archive,
            "\\all" => Role::All,
            "\\flagged" => Role::Flagged,
            _ => return None,
        })
    }

    /// Names (decoded, compared case-insensitively against the full path or
    /// the last path component) used when the server has no SPECIAL-USE.
    fn fallback_names(self) -> &'static [&'static str] {
        match self {
            Role::Inbox => &[],
            Role::Sent => &[
                "Sent", "Sent Messages", "Sent Items", "Sent Mail", "[Gmail]/Sent Mail",
                "[Google Mail]/Sent Mail", "Gesendet", "Gesendete Objekte", "Gesendete Elemente",
                "Envoyés", "Éléments envoyés", "Enviados", "Inviata", "Posta inviata", "Verzonden",
                "Отправленные",
            ],
            Role::Drafts => &[
                "Drafts", "Draft", "[Gmail]/Drafts", "[Google Mail]/Drafts", "Entwürfe",
                "Brouillons", "Borradores", "Bozze", "Concepten", "Черновики",
            ],
            Role::Junk => &[
                "Junk", "Spam", "Junk E-mail", "Junk Email", "Junk Mail", "Bulk Mail", "Bulk",
                "[Gmail]/Spam", "[Google Mail]/Spam", "Courrier indésirable", "Correo no deseado",
                "Posta indesiderata", "Спам",
            ],
            Role::Trash => &[
                "Trash", "Deleted Messages", "Deleted Items", "Deleted", "Bin", "[Gmail]/Trash",
                "[Gmail]/Bin", "[Google Mail]/Trash", "[Google Mail]/Bin", "Papierkorb",
                "Gelöschte Objekte", "Gelöschte Elemente", "Corbeille", "Papelera", "Cestino",
                "Prullenbak", "Корзина", "Удаленные",
            ],
            Role::Archive => &["Archive", "Archives", "Archived", "Archiv"],
            Role::All => &["[Gmail]/All Mail", "[Google Mail]/All Mail", "All Mail"],
            Role::Flagged => &["[Gmail]/Starred", "[Google Mail]/Starred", "Starred", "Flagged"],
        }
    }
}

/// One LIST entry as returned by the server, before classification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawFolder {
    pub name: String,
    pub delimiter: Option<String>,
    /// Attributes as sent, e.g. `\Sent`, `\Noselect`, `\HasChildren`.
    pub attributes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    /// Raw (modified UTF-7) name: the folder id.
    pub name: String,
    /// Decoded name for display.
    pub display: String,
    pub delimiter: Option<String>,
    pub role: Option<Role>,
    pub selectable: bool,
    /// Gmail's `\Important` and similar server views we never show.
    pub hidden: bool,
}

/// The account's folders with roles assigned.
#[derive(Clone, Debug, Default)]
pub struct FolderList {
    pub folders: Vec<Folder>,
}

impl FolderList {
    pub fn classify(raw: Vec<RawFolder>) -> Self {
        let mut folders: Vec<Folder> = raw
            .into_iter()
            .map(|r| {
                let attrs: Vec<String> = r.attributes.iter().map(|a| a.to_ascii_lowercase()).collect();
                let has = |a: &str| attrs.iter().any(|x| x == a);
                let selectable = !has("\\noselect") && !has("\\nonexistent");
                let is_inbox = r.name.eq_ignore_ascii_case("INBOX");
                let role = if is_inbox {
                    Some(Role::Inbox)
                } else {
                    attrs.iter().find_map(|a| Role::from_attribute(a))
                };
                Folder {
                    display: utf7::decode_lossy(&r.name),
                    name: if is_inbox { "INBOX".into() } else { r.name },
                    delimiter: r.delimiter,
                    role: role.filter(|_| selectable),
                    selectable,
                    hidden: has("\\important"),
                }
            })
            .collect();

        // A role is held by at most one folder: the first one the server marked.
        let mut seen = BTreeSet::new();
        for f in &mut folders {
            if let Some(role) = f.role {
                if !seen.insert(role) {
                    f.role = None;
                }
            }
        }

        // Name fallback for roles the server did not mark, in preference order.
        for role in [Role::Sent, Role::Drafts, Role::Junk, Role::Trash, Role::Archive, Role::All, Role::Flagged] {
            if seen.contains(&role) {
                continue;
            }
            let found = role.fallback_names().iter().find_map(|want| {
                folders.iter().position(|f| {
                    f.selectable && f.role.is_none() && !f.hidden && name_matches(f, want)
                })
            });
            if let Some(i) = found {
                folders[i].role = Some(role);
                seen.insert(role);
            }
        }
        Self { folders }
    }

    pub fn by_role(&self, role: Role) -> Option<&Folder> {
        self.folders.iter().find(|f| f.role == Some(role))
    }

    pub fn by_name(&self, name: &str) -> Option<&Folder> {
        if name.eq_ignore_ascii_case("INBOX") {
            return self.folders.iter().find(|f| f.name == "INBOX");
        }
        self.folders.iter().find(|f| f.name == name)
    }

    pub fn role_of(&self, name: &str) -> Option<Role> {
        if name.eq_ignore_ascii_case("INBOX") {
            return Some(Role::Inbox);
        }
        self.by_name(name).and_then(|f| f.role)
    }

    /// User folders for [`mail_core::MailBackend::labels`]: selectable, no
    /// role, not hidden, sorted by display name.
    pub fn user_labels(&self) -> Vec<Label> {
        let mut out: Vec<Label> = self
            .folders
            .iter()
            .filter(|f| f.selectable && f.role.is_none() && !f.hidden)
            .map(|f| Label {
                id: f.name.clone(),
                name: pretty_name(f),
                color: None,
            })
            .collect();
        out.sort_by_cached_key(|l| l.name.to_lowercase());
        out
    }
}

/// The decoded path with the hierarchy delimiter shown as `/`, and the
/// `INBOX.` prefix of Courier-style servers dropped.
pub fn pretty_name(f: &Folder) -> String {
    let mut name = f.display.as_str();
    if let Some(d) = f.delimiter.as_deref().filter(|d| !d.is_empty()) {
        let prefix_len = "INBOX".len() + d.len();
        if name.len() > prefix_len
            && name.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("INBOX"))
            && name.get(5..).is_some_and(|r| r.starts_with(d))
        {
            name = &name[prefix_len..];
        }
        if d != "/" {
            return mail_core::sanitize_display(&name.replace(d, "/"));
        }
    }
    mail_core::sanitize_display(name)
}

fn name_matches(f: &Folder, want: &str) -> bool {
    if f.display.eq_ignore_ascii_case(want) || f.display.to_lowercase() == want.to_lowercase() {
        return true;
    }
    // "INBOX.Sent" / "INBOX/Sent" on servers that nest everything under INBOX.
    if let Some(d) = f.delimiter.as_deref().filter(|d| !d.is_empty()) {
        if !want.contains('/') {
            if let Some((parent, leaf)) = f.display.rsplit_once(d) {
                return parent.eq_ignore_ascii_case("INBOX") && leaf.to_lowercase() == want.to_lowercase();
            }
        }
    }
    false
}

/// Flag state relevant to labels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FlagState {
    pub seen: bool,
    pub flagged: bool,
    pub draft: bool,
    pub deleted: bool,
}

impl FlagState {
    #[cfg(test)]
    pub fn from_names<'a>(names: impl IntoIterator<Item = &'a str>) -> Self {
        let mut s = Self::default();
        for n in names {
            match n.to_ascii_lowercase().as_str() {
                "\\seen" => s.seen = true,
                "\\flagged" => s.flagged = true,
                "\\draft" => s.draft = true,
                "\\deleted" => s.deleted = true,
                _ => {}
            }
        }
        s
    }

    /// Compact form for sync tokens.
    pub fn bits(self) -> u8 {
        u8::from(self.seen) | u8::from(self.flagged) << 1 | u8::from(self.draft) << 2 | u8::from(self.deleted) << 3
    }
}

/// Labels for a message in `folder` (raw name) with role `role`, given its
/// flags and, on Gmail, its `X-GM-LABELS`.
pub fn summary_labels(
    folder: &str,
    role: Option<Role>,
    flags: FlagState,
    gmail_labels: Option<&[String]>,
) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    match role {
        Some(r) => {
            if let Some(l) = r.label() {
                out.insert(l.to_string());
            }
        }
        None => {
            out.insert(folder.to_string());
        }
    }
    if !flags.seen {
        out.insert(labels::UNREAD.to_string());
    }
    if flags.flagged {
        out.insert(labels::STARRED.to_string());
    }
    if flags.draft {
        out.insert(labels::DRAFT.to_string());
    }
    for gl in gmail_labels.unwrap_or_default() {
        let system = match gl.to_ascii_lowercase().as_str() {
            "\\inbox" => Some(Some(labels::INBOX)),
            "\\sent" => Some(Some(labels::SENT)),
            "\\draft" | "\\drafts" => Some(Some(labels::DRAFT)),
            "\\spam" | "\\junk" => Some(Some(labels::SPAM)),
            "\\trash" => Some(Some(labels::TRASH)),
            s if s.starts_with('\\') => Some(None), // \Important, \Starred (a flag), ...
            _ => None,
        };
        match system {
            Some(Some(l)) => {
                out.insert(l.to_string());
            }
            Some(None) => {}
            None if !gl.is_empty() && !gl.contains(['\r', '\n', '\0']) => {
                out.insert(gl.clone());
            }
            None => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(name: &str, attrs: &[&str]) -> RawFolder {
        RawFolder {
            name: name.into(),
            delimiter: Some("/".into()),
            attributes: attrs.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn special_use_wins_over_names() {
        let list = FolderList::classify(vec![
            raw("INBOX", &[]),
            raw("Sent", &[]),
            raw("Sent Messages", &["\\Sent"]),
            raw("[Gmail]", &["\\Noselect", "\\HasChildren"]),
            raw("[Gmail]/All Mail", &["\\All", "\\HasNoChildren"]),
            raw("[Gmail]/Important", &["\\Important"]),
            raw("Work", &[]),
            raw("Entw&APw-rfe", &[]),
        ]);
        assert_eq!(list.by_role(Role::Sent).unwrap().name, "Sent Messages");
        assert_eq!(list.by_role(Role::All).unwrap().name, "[Gmail]/All Mail");
        assert_eq!(list.by_role(Role::Drafts).unwrap().name, "Entw&APw-rfe");
        assert_eq!(list.role_of("inbox"), Some(Role::Inbox));
        let labels: Vec<_> = list.user_labels().into_iter().map(|l| (l.id, l.name)).collect();
        // "Sent" lost the Sent role to the marked folder, so it is a user folder.
        assert_eq!(labels, vec![("Sent".to_string(), "Sent".to_string()), ("Work".into(), "Work".into())]);
    }

    #[test]
    fn name_fallbacks() {
        let mut items = vec![
            raw("INBOX", &[]),
            raw("Deleted Messages", &[]),
            raw("Bulk Mail", &[]),
            raw("Sent Items", &[]),
        ];
        items.push(RawFolder {
            name: "INBOX.Drafts".into(),
            delimiter: Some(".".into()),
            attributes: vec![],
        });
        items.push(RawFolder {
            name: "INBOX.Projects.2026".into(),
            delimiter: Some(".".into()),
            attributes: vec![],
        });
        let list = FolderList::classify(items);
        assert_eq!(list.by_role(Role::Trash).unwrap().name, "Deleted Messages");
        assert_eq!(list.by_role(Role::Junk).unwrap().name, "Bulk Mail");
        assert_eq!(list.by_role(Role::Sent).unwrap().name, "Sent Items");
        assert_eq!(list.by_role(Role::Drafts).unwrap().name, "INBOX.Drafts");
        assert!(list.by_role(Role::Archive).is_none());
        let labels = list.user_labels();
        assert_eq!(labels.len(), 1);
        assert_eq!(labels[0].id, "INBOX.Projects.2026");
        assert_eq!(labels[0].name, "Projects/2026");
    }

    #[test]
    fn labels_from_flags() {
        let unread = FlagState::from_names(["\\Recent"]);
        let l = summary_labels("INBOX", Some(Role::Inbox), unread, None);
        assert_eq!(l, ["INBOX", "UNREAD"].iter().map(|s| s.to_string()).collect());

        let read_starred = FlagState::from_names(["\\Seen", "\\FLAGGED"]);
        let l = summary_labels("Work", None, read_starred, None);
        assert_eq!(l, ["STARRED", "Work"].iter().map(|s| s.to_string()).collect());

        let l = summary_labels("Junk", Some(Role::Junk), FlagState::from_names(["\\Seen"]), None);
        assert_eq!(l, ["SPAM"].iter().map(|s| s.to_string()).collect());

        let l = summary_labels("Archive", Some(Role::Archive), FlagState::from_names(["\\Seen"]), None);
        assert!(l.is_empty());

        let gm = vec!["\\Inbox".to_string(), "\\Important".into(), "Receipts".into()];
        let l = summary_labels("[Gmail]/All Mail", Some(Role::All), FlagState::from_names(["\\Seen"]), Some(&gm));
        assert_eq!(l, ["INBOX", "Receipts"].iter().map(|s| s.to_string()).collect());
    }

    #[test]
    fn flag_bits() {
        assert_eq!(FlagState::from_names(["\\Seen", "\\Flagged"]).bits(), 0b11);
        assert_eq!(FlagState::from_names(["\\Deleted"]).bits(), 0b1000);
    }
}
