use std::time::{Duration, Instant};

use iced::Task;

use super::{App, Message, message_menu};
use crate::store::{self, Kind, Status};

// whatsapp takes a message back for everyone for about two days and a half
const FOR_EVERYONE_SECONDS: i64 = 60 * 60 * 60;
const UNDO_TIME: Duration = Duration::from_secs(5);

#[derive(Debug, Clone)]
pub enum DeletionMessage {
    ForMe(Vec<String>),
    ForEveryone(Vec<String>),
    Undo,
}

// already out of sight, but only deleted once nobody can take it back any more
pub struct PendingDeletion {
    chat: String,
    ids: Vec<String>,
    starts_at: Instant,
}

impl PendingDeletion {
    pub(super) fn hides(&self, chat: &str, id: &str) -> bool {
        self.chat == chat && self.ids.iter().any(|deleted| deleted == id)
    }
}

impl App {
    pub(super) fn update_deletion(&mut self, message: DeletionMessage) -> Task<Message> {
        self.layer = None;

        match message {
            DeletionMessage::ForMe(ids) => self.hide_deleted(ids),
            DeletionMessage::ForEveryone(ids) => self.delete_for_everyone(ids),
            DeletionMessage::Undo => {
                self.pending_deletion = None;
                self.toast = None;
                self.reload();

                Task::none()
            }
        }
    }

    fn hide_deleted(&mut self, ids: Vec<String>) -> Task<Message> {
        let earlier = self.delete_pending();

        let Some(chat) = self.open_chat.as_ref().map(|chat| chat.id.clone()) else {
            return earlier;
        };

        // nobody has an unsent one, so it goes at once
        let mut ids = ids;
        ids.retain(|id| !self.drop_unsent(&chat, id));

        if ids.is_empty() {
            self.stop_selecting();
            self.reload();

            return earlier;
        }

        let words = match ids.len() {
            1 => String::from("Message deleted for me"),
            count => format!("{count} messages deleted for me"),
        };

        self.pending_deletion = Some(PendingDeletion {
            chat,
            ids,
            starts_at: Instant::now() + UNDO_TIME,
        });
        self.stop_selecting();
        self.show_undo_toast(words, UNDO_TIME);
        self.reload();

        earlier
    }

    pub(super) fn delete_when_due(&mut self, now: Instant) -> Task<Message> {
        let is_due = self
            .pending_deletion
            .as_ref()
            .is_some_and(|deletion| deletion.starts_at <= now);

        if is_due {
            return self.delete_pending();
        }

        Task::none()
    }

    fn delete_pending(&mut self) -> Task<Message> {
        let Some(deletion) = self.pending_deletion.take() else {
            return Task::none();
        };

        let mut deletions = Vec::new();

        for id in deletion.ids {
            let Some(change) = self.change_in(&deletion.chat, &id) else {
                self.reload();

                return self.say_offline();
            };

            deletions.push(Task::perform(change.delete_for_me(), |result| {
                message_menu::report("Could not delete the message", result)
            }));
        }

        Task::batch(deletions)
    }

    fn delete_for_everyone(&mut self, ids: Vec<String>) -> Task<Message> {
        let mut deletions = Vec::new();

        for id in ids {
            let Some(change) = self.message_change(&id) else {
                return self.say_offline();
            };

            deletions.push(Task::perform(change.delete_for_everyone(), |result| {
                message_menu::report("Could not delete the message for everyone", result)
            }));
        }

        self.stop_selecting();

        Task::batch(deletions)
    }

    // each of them, otherwise the button would only do half of what it says
    pub fn can_delete_for_everyone(&self, ids: &[String]) -> bool {
        let Some(chat) = &self.open_chat else {
            return false;
        };

        let now = chrono::Utc::now().timestamp();
        let is_admin = chat.group.as_ref().is_some_and(|group| group.i_am_admin);

        ids.iter().all(|id| {
            chat.messages
                .iter()
                .find(|message| message.id == *id)
                .is_some_and(|message| can_take_back(message, is_admin, now))
        })
    }
}

fn can_take_back(message: &store::Message, is_admin: bool, now: i64) -> bool {
    let is_there = !message.is_deleted() && message.kind != Kind::Waiting;
    let arrived = message.status >= Status::Sent;
    let is_young = now - message.sent_at < FOR_EVERYONE_SECONDS;

    is_there && arrived && is_young && (message.from_me || is_admin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::message_menu::tests::message;

    #[test]
    fn only_young_messages_of_mine_or_of_my_group_can_be_taken_back() {
        let mine = message(true, 1000);
        let theirs = message(false, 1000);

        assert!(can_take_back(&mine, false, 1010));
        assert!(!can_take_back(&mine, false, 1000 + FOR_EVERYONE_SECONDS));
        assert!(!can_take_back(&theirs, false, 1010));
        assert!(can_take_back(&theirs, true, 1010));

        let failed = store::Message {
            status: Status::Failed,
            ..mine
        };
        assert!(!can_take_back(&failed, true, 1010));
    }
}
