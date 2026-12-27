use std::time::{Duration, Instant};

use iced::Task;

use super::{App, Message, message_menu};
use crate::store::{self, Kind, Status};
use crate::whatsapp::MessagePlace;

// whatsapp takes a message back for everyone for about two days and a half
const FOR_EVERYONE_SECONDS: i64 = 60 * 60 * 60;
const UNDO_TIME: Duration = Duration::from_secs(5);
const FAILED: &str = "Could not delete the message";

#[derive(Debug, Clone)]
pub enum DeletionMessage {
    ForMe(Vec<String>),
    ForEveryone(Vec<String>),
    Undo,
    ForMeFinished(MessagePlace, Result<(), String>),
}

// can still be taken back. the store hides these messages and knows them after a restart too
pub struct PendingDeletion {
    chat: String,
    ids: Vec<String>,
    starts_at: Instant,
}

impl App {
    pub(super) fn update_deletion(&mut self, message: DeletionMessage) -> Task<Message> {
        match message {
            DeletionMessage::ForMe(ids) => {
                self.layer = None;

                return self.hide_deleted(ids);
            }
            DeletionMessage::ForEveryone(ids) => {
                self.layer = None;

                return self.delete_for_everyone(ids);
            }
            DeletionMessage::Undo => return self.undo_deletion(),
            DeletionMessage::ForMeFinished(place, result) => {
                self.finish_deletion(place, result);
            }
        }

        Task::none()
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

        if let Err(error) = self.store.hide_messages(&chat, &ids) {
            self.show_failure(FAILED, error);

            return earlier;
        }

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

    fn undo_deletion(&mut self) -> Task<Message> {
        self.toast = None;

        let Some(deletion) = self.pending_deletion.take() else {
            return Task::none();
        };

        self.show_again(&deletion.chat, &deletion.ids);

        // it can have waited to be sent
        self.send_next(deletion.chat)
    }

    fn delete_pending(&mut self) -> Task<Message> {
        let Some(deletion) = self.pending_deletion.take() else {
            return Task::none();
        };

        let mut deletions = Vec::new();

        for id in deletion.ids {
            deletions.push(self.delete_for_me(deletion.chat.clone(), id));
        }

        Task::batch(deletions)
    }

    // what was deleted offline or right before the app was closed
    pub(super) fn delete_everything_hidden(&self) -> Task<Message> {
        let hidden = self.store.hidden_messages().unwrap_or_else(|error| {
            log::error!("failed to look for deleted messages: {error}");

            Vec::new()
        });
        let mut deletions = Vec::new();

        for (chat, id) in hidden {
            let can_be_undone = self
                .pending_deletion
                .as_ref()
                .is_some_and(|pending| pending.chat == chat && pending.ids.contains(&id));

            if !can_be_undone {
                deletions.push(self.delete_for_me(chat, id));
            }
        }

        Task::batch(deletions)
    }

    // while offline it stays hidden and waits for a connection
    fn delete_for_me(&self, chat: String, id: String) -> Task<Message> {
        let Some(change) = self.change_in(&chat, &id) else {
            return Task::none();
        };

        let place = MessagePlace { chat, id };
        let delete = async move {
            let result = change.delete_for_me().await;

            result.map_err(|error| error.to_string())
        };

        Task::perform(delete, move |result| {
            Message::Delete(DeletionMessage::ForMeFinished(place.clone(), result))
        })
    }

    fn finish_deletion(&mut self, place: MessagePlace, result: Result<(), String>) {
        let Err(problem) = result else {
            return self.reload();
        };

        // the next connection tries again
        if !self.is_online() {
            log::warn!("failed to delete a message: {problem}");

            return;
        }

        self.show_again(&place.chat, &[place.id]);
        self.show_failure(FAILED, problem);
    }

    fn show_again(&mut self, chat: &str, ids: &[String]) {
        if let Err(error) = self.store.show_messages(chat, ids) {
            log::error!("failed to show a message again: {error}");
        }

        self.reload();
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
    let is_there = !message.is_deleted() && !matches!(message.kind, Kind::Waiting | Kind::Call);
    let arrived = message.status >= Status::Sent;
    let is_young = now - message.sent_at < FOR_EVERYONE_SECONDS;

    is_there && arrived && is_young && (message.from_me || is_admin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::layers::tests::{FRIEND, app_with_open_chat};
    use crate::app::message_menu::tests::message;

    fn shown_ids(app: &App) -> Vec<&str> {
        let chat = app.open_chat.as_ref().expect("the chat is open");

        chat.messages.iter().map(|message| message.id.as_str()).collect()
    }

    fn delete(app: &mut App, ids: &[&str]) {
        let ids = ids.iter().map(|id| String::from(*id)).collect();
        let _ = app.update(Message::Delete(DeletionMessage::ForMe(ids)));
    }

    #[test]
    fn a_message_deleted_offline_stays_away_until_whatsapp_knows_it() {
        let mut app = app_with_open_chat();
        delete(&mut app, &["m4", "m1"]);
        assert_eq!(shown_ids(&app), ["m0", "m2", "m3"]);
        assert_eq!(app.chats[0].last_at, 3);

        // nobody can take it back any more, and it is not forgotten either
        let _ = app.delete_when_due(Instant::now() + UNDO_TIME);
        app.reload();
        assert_eq!(shown_ids(&app), ["m0", "m2", "m3"]);
        assert_eq!(
            app.store.hidden_messages().expect("failed to read").len(),
            2
        );
    }

    #[test]
    fn undo_and_a_refusal_bring_the_message_back() {
        let mut app = app_with_open_chat();
        delete(&mut app, &["m4"]);
        let _ = app.update(Message::Delete(DeletionMessage::Undo));
        assert_eq!(shown_ids(&app).len(), 5);

        delete(&mut app, &["m4"]);
        let _ = app.delete_when_due(Instant::now() + UNDO_TIME);
        let refused = |app: &mut App| {
            let place = MessagePlace {
                chat: FRIEND.into(),
                id: "m4".into(),
            };

            app.finish_deletion(place, Err(String::from("no")));
        };

        // without a connection it only has to wait
        refused(&mut app);
        assert_eq!(shown_ids(&app).len(), 4);

        app.connection = crate::app::Connection::Online;
        refused(&mut app);
        assert_eq!(shown_ids(&app).len(), 5);
    }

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
