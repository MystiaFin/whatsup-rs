use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

use iced::Task;

use super::{App, Message};
use crate::whatsapp::{self, PhotoToSend, SendResult};

const PAUSE: Duration = Duration::from_secs(5);

// each chat sends one message after the other, so they arrive in the order they were written.
// what waits is only in the store, where it also survives a restart
#[derive(Default)]
pub struct Outbox {
    // a message of these is on its way
    busy_chats: HashSet<String>,
}

#[derive(Debug, Clone)]
pub enum OutboxMessage {
    // something new waits in this chat
    Written(String),
    Finished(String, SendResult),
}

impl App {
    pub(super) fn update_outbox(&mut self, message: OutboxMessage) -> Task<Message> {
        match message {
            OutboxMessage::Written(chat) => {
                self.reload();

                self.send_next(chat)
            }
            OutboxMessage::Finished(chat, result) => self.finish_send(chat, result),
        }
    }

    // whatever was written while nobody could send it
    pub(super) fn send_everything_unsent(&mut self) -> Task<Message> {
        let chats = self.store.chats_with_unsent().unwrap_or_else(|error| {
            log::error!("failed to look for unsent messages: {error}");

            Vec::new()
        });
        let mut sends = Vec::new();

        for chat in chats {
            sends.push(self.send_next(chat));
        }

        Task::batch(sends)
    }

    pub(super) fn send_next(&mut self, chat: String) -> Task<Message> {
        let Some(client) = self.client.clone().filter(|_| self.is_online()) else {
            return Task::none();
        };

        let Some(id) = self.take_unsent(&chat) else {
            return Task::none();
        };

        let send = whatsapp::send_unsent(client, self.store.clone(), chat.clone(), id);

        Task::perform(send, move |result| {
            Message::Outbox(OutboxMessage::Finished(chat.clone(), result))
        })
    }

    // the id of the next message, none while another one of this chat is on its way
    fn take_unsent(&mut self, chat: &str) -> Option<String> {
        if self.is_busy(chat) {
            return None;
        }

        let unsent = self.store.next_unsent(chat).unwrap_or_else(|error| {
            log::error!("failed to read an unsent message: {error}");

            None
        })?;

        self.outbox.busy_chats.insert(String::from(chat));

        Some(unsent)
    }

    // a chat can move to another id while one of its messages is on its way
    fn is_busy(&self, chat: &str) -> bool {
        let current_id = |id: &str| self.store.resolve(id).unwrap_or_else(|_| String::from(id));
        let chat = current_id(chat);

        self.outbox.busy_chats.iter().any(|busy| current_id(busy) == chat)
    }

    fn finish_send(&mut self, chat: String, result: SendResult) -> Task<Message> {
        self.outbox.busy_chats.remove(&chat);
        self.reload();

        if result != SendResult::Interrupted {
            return self.send_next(chat);
        }

        // the connection can be back already, then nothing else would start it again
        let wait = async move {
            tokio::time::sleep(PAUSE).await;

            chat
        };

        Task::perform(wait, |chat| Message::Outbox(OutboxMessage::Written(chat)))
    }

    pub(super) fn send_again(&mut self, id: &str) -> Task<Message> {
        let Some(chat) = self.open_chat.as_ref().map(|chat| chat.id.clone()) else {
            return Task::none();
        };

        if let Err(error) = self.store.send_again(&chat, id) {
            self.show_failure("The message could not be sent again", error);

            return Task::none();
        }

        self.reload();

        self.send_next(chat)
    }

    // returns false when the message is with whatsapp, or on its way there
    pub(super) fn drop_unsent(&mut self, chat: &str, id: &str) -> bool {
        if self.is_busy(chat) {
            return false;
        }

        self.store.remove_unsent(chat, id).unwrap_or_else(|error| {
            log::error!("failed to remove an unsent message: {error}");

            false
        })
    }

    pub(super) fn write_picture(&mut self, chat: String, path: PathBuf) -> Task<Message> {
        let store = self.store.clone();

        let write = async move {
            let account = store.account().await;
            let photo = tokio::task::spawn_blocking(move || whatsapp::prepare_image(path))
                .await
                .map_err(|error| error.to_string())??;

            let outgoing = PhotoToSend {
                chat: chat.clone(),
                photo,
                caption: String::new(),
                answers: None,
            };

            whatsapp::write_photo(store, account, outgoing).await?;

            Ok(chat)
        };

        Task::perform(write, |result: Result<String, String>| match result {
            Ok(chat) => Message::Outbox(OutboxMessage::Written(chat)),
            Err(error) => {
                log::warn!("failed to prepare a photo: {error}");

                Message::Toast(String::from("This photo could not be read"))
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{ChatMessage, DeletionMessage, DraftMessage, MessageAction};
    use crate::store::{NewMessage, Sent, Status, Store};
    use crate::whatsapp::Update;
    use iced::widget::text_editor::{Action, Edit};
    use std::path::Path;
    use std::sync::Arc;

    const ANA: &str = "1@s.whatsapp.net";
    const BIMA: &str = "2@s.whatsapp.net";

    fn start_app(database: &Path) -> App {
        let store = Store::open(database).expect("failed to open store");

        App::new(Arc::new(store)).0
    }

    fn write(app: &mut App, chat: &str, text: &str) {
        let paste = Action::Edit(Edit::Paste(Arc::new(String::from(text))));

        for message in [
            Message::Chat(ChatMessage::Open(String::from(chat))),
            Message::Draft(DraftMessage::Change(paste)),
            Message::Draft(DraftMessage::Send),
        ] {
            let _ = app.update(message);
        }
    }

    fn read(app: &App, chat: &str) -> Vec<(String, Status)> {
        let messages = app.store.messages(chat, 50, None).expect("failed to read");

        messages
            .into_iter()
            .map(|message| (message.text, message.status))
            .collect()
    }

    // what whatsapp and the phones do with a message
    #[derive(Default)]
    struct Phones {
        received_ids: Vec<String>,
    }

    impl Phones {
        fn receive(&mut self, id: &str) {
            self.received_ids.push(String::from(id));
        }

        fn shown_count(&self) -> usize {
            HashSet::<&String>::from_iter(&self.received_ids).len()
        }
    }

    fn confirm(app: &mut App, chat: &str, id: &str) {
        let sent = Sent {
            proto: &[],
            keys: None,
            timer: None,
        };
        app.store.finish_send(chat, id, &sent).expect("failed to finish");

        let _ = app.finish_send(String::from(chat), SendResult::Sent);
    }

    #[test]
    fn a_message_written_offline_arrives_once_also_after_a_restart() {
        let file = std::env::temp_dir().join(format!("wa-iced-outbox-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let mut phones = Phones::default();

        let mut app = start_app(&file);
        write(&mut app, ANA, "one");
        write(&mut app, ANA, "two");
        assert_eq!(
            read(&app, ANA),
            [
                (String::from("one"), Status::Sending),
                (String::from("two"), Status::Sending)
            ]
        );
        assert!(app.draft().expect("the chat is open").content.text().trim().is_empty());

        // the first one leaves, and the app stops before the answer comes
        let first = app.take_unsent(ANA).expect("something waits");
        phones.receive(&first);
        drop(app);

        let mut app = start_app(&file);
        assert!(read(&app, ANA).iter().all(|(_, status)| *status == Status::Sending));

        while let Some(id) = app.take_unsent(ANA) {
            phones.receive(&id);
            confirm(&mut app, ANA, &id);
        }

        assert_eq!(phones.received_ids.len(), 3);
        assert_eq!(phones.shown_count(), 2);
        assert!(read(&app, ANA).iter().all(|(_, status)| *status == Status::Sent));
        drop(app);

        // nothing is left for the next start
        let mut app = start_app(&file);
        assert_eq!(app.take_unsent(ANA), None);
        drop(app);

        std::fs::remove_file(file).expect("failed to clean up");
    }

    #[test]
    fn a_chat_sends_one_at_a_time_and_does_not_wait_for_another_chat() {
        let mut app = start_app(Path::new(":memory:"));
        write(&mut app, ANA, "one");
        write(&mut app, ANA, "two");
        write(&mut app, BIMA, "three");

        let first = app.take_unsent(ANA).expect("something waits");
        assert_eq!(app.take_unsent(ANA), None);
        assert!(app.take_unsent(BIMA).is_some());

        // the line broke, so the same one goes again before the second
        let _ = app.finish_send(String::from(ANA), SendResult::Interrupted);
        assert_eq!(app.take_unsent(ANA), Some(first));
    }

    #[test]
    fn a_chat_that_moves_to_another_id_still_sends_one_at_a_time() {
        const PRIVATE_ANA: &str = "77@lid";

        let mut app = start_app(Path::new(":memory:"));
        write(&mut app, PRIVATE_ANA, "one");
        assert!(app.take_unsent(PRIVATE_ANA).is_some());

        app.store.link_ids(PRIVATE_ANA, ANA).expect("failed to link");
        assert_eq!(app.take_unsent(ANA), None);

        let _ = app.finish_send(String::from(PRIVATE_ANA), SendResult::Interrupted);
        assert!(app.take_unsent(ANA).is_some());
    }

    #[test]
    fn a_message_on_its_way_cannot_be_dropped() {
        let mut app = start_app(Path::new(":memory:"));
        write(&mut app, ANA, "one");

        let id = app.take_unsent(ANA).expect("something waits");
        assert!(!app.drop_unsent(ANA, &id));

        let _ = app.finish_send(String::from(ANA), SendResult::Interrupted);
        assert!(app.drop_unsent(ANA, &id));
        assert!(read(&app, ANA).is_empty());
    }

    #[test]
    fn a_message_deleted_while_it_waits_is_never_sent() {
        let mut app = start_app(Path::new(":memory:"));
        write(&mut app, ANA, "one");
        write(&mut app, ANA, "two");

        let first = app.take_unsent(ANA).expect("something waits");
        let _ = app.update(Message::Delete(DeletionMessage::ForMe(vec![first.clone()])));
        assert!(!app.store.is_waiting(ANA, &first).expect("failed to read"));

        // the line broke, the second one goes on without the deleted one
        let _ = app.finish_send(String::from(ANA), SendResult::Interrupted);
        let second = app.take_unsent(ANA).expect("the second one waits");
        assert_ne!(second, first);
        confirm(&mut app, ANA, &second);
        assert!(app.store.chats_with_unsent().expect("failed to read").is_empty());

        let _ = app.update(Message::Delete(DeletionMessage::Undo));
        assert_eq!(app.take_unsent(ANA), Some(first));
    }

    #[test]
    fn a_failed_message_goes_out_again_when_asked() {
        let mut app = start_app(Path::new(":memory:"));
        write(&mut app, ANA, "one");

        let id = app.take_unsent(ANA).expect("something waits");
        app.store.fail_send(ANA, &id).expect("failed to mark");
        let _ = app.finish_send(String::from(ANA), SendResult::Refused);
        assert_eq!(app.take_unsent(ANA), None);

        let _ = app.update(Message::Act(id.clone(), MessageAction::SendAgain));
        assert_eq!(app.take_unsent(ANA), Some(id));
    }

    // a client that was never connected, so the whole way is used except for the network
    #[tokio::test]
    async fn without_a_connection_messages_and_read_marks_keep_waiting() {
        let session = std::env::temp_dir().join(format!("wa-iced-line-{}.db", std::process::id()));
        let backend = whatsapp_rust::prelude::SqliteStore::open(&session.to_string_lossy())
            .await
            .expect("failed to open a session");
        let bot = whatsapp_rust::prelude::Bot::builder()
            .with_backend(backend)
            .build()
            .await
            .expect("failed to build a client");

        let mut app = start_app(Path::new(":memory:"));
        write(&mut app, ANA, "one");
        let _ = app.update(Message::WhatsApp(Update::Client(bot.client())));
        let _ = app.update(Message::WhatsApp(Update::Connected));
        assert!(app.outbox.busy_chats.contains(ANA));

        let messages = app.store.messages(ANA, 1, None).expect("failed to read");
        let result = whatsapp::send_unsent(
            bot.client(),
            app.store.clone(),
            String::from(ANA),
            messages[0].id.clone(),
        )
        .await;

        assert_eq!(result, SendResult::Interrupted);
        assert_eq!(read(&app, ANA), [(String::from("one"), Status::Sending)]);

        let incoming = NewMessage {
            chat: ANA.into(),
            id: String::from("theirs"),
            sender: ANA.into(),
            ..NewMessage::default()
        };
        app.store.add_message(&incoming).expect("failed to add");
        app.store.add_unread(ANA, false).expect("failed to count");
        whatsapp::mark_read(bot.client(), app.store.clone(), String::from(ANA)).await;
        assert_eq!(app.store.chats().expect("failed to read")[0].unread, 1);

        for ending in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{ending}", session.display()));
        }
    }
}
