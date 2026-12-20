//! `MailBackend` for the Gmail REST API. Gmail is natively label based, so
//! this is a thin mapping over [`GmailClient`].

use mail_core::{
    labels, DraftRef, Label, MailBackend, MailError, MailResult, Mailbox, MessageBody,
    MessageSummary, OutgoingMessage, Page, ProviderKind, Changes, Profile,
};

use crate::client::GmailClient;

impl MailBackend for GmailClient {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Gmail
    }

    fn email(&self) -> &str {
        GmailClient::email(self)
    }

    fn profile(&self) -> MailResult<Profile> {
        let p = GmailClient::profile(self)?;
        Ok(Profile {
            email: p.email,
            display_name: p.display_name,
            sync_token: p.history_id,
        })
    }

    fn labels(&self) -> MailResult<Vec<Label>> {
        Ok(GmailClient::labels(self)?)
    }

    fn inbox_unread(&self) -> MailResult<u64> {
        Ok(self.unread_count(labels::INBOX)?)
    }

    fn list(&self, mailbox: &Mailbox, page: Option<&str>, page_size: u32) -> MailResult<Page> {
        let p = self.list_messages(mailbox.list_label(), mailbox.query(), page, page_size)?;
        Ok(Page {
            ids: p.ids,
            next_page: p.next_page_token,
        })
    }

    fn metadata(&self, ids: &[String]) -> Vec<(String, MailResult<MessageSummary>)> {
        self.messages_metadata(ids)
            .into_iter()
            .map(|(id, r)| (id, r.map_err(MailError::from)))
            .collect()
    }

    fn body(&self, id: &str) -> MailResult<MessageBody> {
        Ok(self.message_body(id)?)
    }

    fn changes(&self, sync_token: &str) -> MailResult<Changes> {
        let d = self.history(sync_token)?;
        Ok(Changes {
            sync_token: d.history_id,
            changed: d.changed,
            deleted: d.deleted,
        })
    }

    /// Trash is a dedicated endpoint in Gmail; everything else is a label change.
    fn modify(&self, id: &str, add: &[&str], remove: &[&str]) -> MailResult<()> {
        if add.contains(&labels::TRASH) {
            return Ok(self.trash(id)?);
        }
        if remove.contains(&labels::TRASH) {
            self.untrash(id)?;
        }
        let add: Vec<&str> = add.iter().copied().filter(|l| *l != labels::TRASH).collect();
        let remove: Vec<&str> = remove.iter().copied().filter(|l| *l != labels::TRASH).collect();
        if add.is_empty() && remove.is_empty() {
            return Ok(());
        }
        Ok(self.modify_labels(id, &add, &remove)?)
    }

    fn send(&self, msg: &OutgoingMessage) -> MailResult<()> {
        GmailClient::send(self, msg)?;
        Ok(())
    }

    fn save_draft(
        &self,
        draft: Option<&str>,
        source_message: Option<&str>,
        msg: &OutgoingMessage,
    ) -> MailResult<DraftRef> {
        let existing = match (draft, source_message) {
            (Some(d), _) => Some(d.to_string()),
            (None, Some(m)) => self.draft_for_message(m)?.map(|d| d.draft_id),
            _ => None,
        };
        let d = match existing {
            Some(d) => self.update_draft(&d, msg)?,
            None => self.create_draft(msg)?,
        };
        Ok(DraftRef {
            draft_id: d.draft_id,
            message_id: d.message_id,
        })
    }

    fn send_draft(&self, draft_id: &str, msg: &OutgoingMessage) -> MailResult<()> {
        GmailClient::send_draft(self, draft_id, msg)?;
        Ok(())
    }

    fn delete_draft(&self, draft: Option<&str>, source_message: Option<&str>) -> MailResult<()> {
        let id = match (draft, source_message) {
            (Some(d), _) => Some(d.to_string()),
            (None, Some(m)) => self.draft_for_message(m)?.map(|d| d.draft_id),
            _ => None,
        };
        match id {
            Some(d) => Ok(GmailClient::delete_draft(self, &d)?),
            None => Ok(()),
        }
    }

    fn revoke(&self) -> MailResult<()> {
        Ok(GmailClient::revoke(self)?)
    }

    fn secret(&self) -> &str {
        self.refresh_token()
    }

    fn web_url(&self, message: &MessageSummary) -> Option<String> {
        let thread = &message.thread_id;
        if thread.is_empty() || !thread.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        Some(format!(
            "https://mail.google.com/mail/?authuser={}#all/{}",
            GmailClient::email(self),
            thread
        ))
    }
}
