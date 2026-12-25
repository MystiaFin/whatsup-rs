use std::collections::HashSet;
use std::time::Duration;

use iced::Task;

use super::{App, Message};
use crate::store::HistoryAnchor;
use crate::whatsapp;

// what WhatsApp Web asks for at a time
const MESSAGES_PER_REQUEST: u32 = 50;
// the phone can be switched off
const ANSWER_LIMIT: Duration = Duration::from_secs(30);
// longer would feel broken to the one who pressed send
const TIMER_WAIT_LIMIT: Duration = Duration::from_secs(4);

// brings back what earlier versions did not store. the phone still has it
#[derive(Default)]
pub struct HistoryRequests {
    // one at a time, the phone does the work
    running: Option<HistoryRequest>,
    // chats the phone did not answer for, until the next connection
    unanswered_chats: HashSet<String>,
}

struct HistoryRequest {
    id: String,
    chat: String,
    anchor: HistoryAnchor,
}

impl App {
    // whether the phone is looking for messages of the open chat right now
    pub fn is_asking_phone(&self) -> bool {
        let (Some(chat), Some(request)) = (&self.open_chat, &self.history_requests.running) else {
            return false;
        };

        request.chat == chat.id
    }

    // how long a message may wait for the phone to tell the timer of the chat
    pub(super) fn timer_wait(&self) -> Duration {
        if self.is_asking_phone() {
            return TIMER_WAIT_LIMIT;
        }

        Duration::ZERO
    }

    // only for the messages that are loaded, nobody waits for the rest
    pub(super) fn request_missing_history(&mut self) -> Task<Message> {
        if self.history_requests.running.is_some() || !self.is_online() {
            return Task::none();
        }

        let (Some(open), Some(client)) = (&self.open_chat, &self.client) else {
            return Task::none();
        };

        if self.history_requests.unanswered_chats.contains(&open.id) {
            return Task::none();
        }

        let (Some(oldest), Some(newest)) = (open.messages.first(), open.messages.last()) else {
            return Task::none();
        };

        let gap = self
            .store
            .find_history_gap(&open.id, oldest.sent_at, newest.sent_at);

        let anchor = match gap {
            Ok(Some(anchor)) => anchor,
            Ok(None) => return Task::none(),
            Err(error) => {
                log::error!("failed to look for missing messages: {error}");

                return Task::none();
            }
        };

        let request_id = client.generate_message_id();
        let id = request_id.to_string();
        let ask = whatsapp::request_history(
            client.clone(),
            anchor.clone(),
            MESSAGES_PER_REQUEST,
            request_id,
        );

        self.history_requests.running = Some(HistoryRequest {
            id: id.clone(),
            chat: open.id.clone(),
            anchor,
        });

        let wait_for_answer = async move {
            match ask.await {
                Ok(()) => tokio::time::sleep(ANSWER_LIMIT).await,
                Err(error) => log::warn!("failed to ask the phone for messages: {error}"),
            }
        };

        Task::perform(wait_for_answer, move |()| {
            Message::HistoryUnanswered(id.clone())
        })
    }

    // the messages are already stored, this looks whether more are missing
    pub(super) fn finish_history_request(&mut self, id: &str) -> Task<Message> {
        self.reload();

        let Some(request) = self.take_history_request(id) else {
            return Task::none();
        };

        let marked = self.store.mark_history_asked(
            &request.chat,
            &request.anchor,
            MESSAGES_PER_REQUEST,
        );

        // without the mark the same question would follow again and again
        if let Err(error) = marked {
            log::error!("failed to note what the phone was asked: {error}");
            self.history_requests.unanswered_chats.insert(request.chat);
        }

        self.request_missing_history()
    }

    pub(super) fn give_up_history_request(&mut self, id: &str) {
        if let Some(request) = self.take_history_request(id) {
            self.history_requests.unanswered_chats.insert(request.chat);
        }
    }

    // none when it is not the running one, its answer came too late
    fn take_history_request(&mut self, id: &str) -> Option<HistoryRequest> {
        self.history_requests
            .running
            .take_if(|request| request.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{NewMessage, Store};
    use std::path::Path;
    use std::sync::Arc;

    const FRIEND: &str = "1@s.whatsapp.net";

    // the open chat has one message from an earlier version, and the phone was asked for it
    fn app_that_asked() -> App {
        let store = Arc::new(Store::open(Path::new(":memory:")).expect("failed to open store"));
        let old_message = NewMessage {
            chat: FRIEND.into(),
            id: "A".into(),
            sender: FRIEND.into(),
            text: "halo".into(),
            sent_at: 10,
            ..NewMessage::default()
        };
        store.add_message(&old_message).expect("failed to add");

        // the task would connect, nothing here runs it
        let (mut app, _) = App::new(store);
        let _ = app.update(Message::OpenChat(FRIEND.into()));

        app.history_requests.running = Some(HistoryRequest {
            id: "request".into(),
            chat: FRIEND.into(),
            anchor: find_gap(&app).expect("the message is incomplete"),
        });

        app
    }

    fn find_gap(app: &App) -> Option<HistoryAnchor> {
        app.store
            .find_history_gap(FRIEND, 0, 100)
            .expect("failed to look for a gap")
    }

    #[test]
    fn an_answer_ends_the_request_and_nothing_is_asked_twice() {
        let mut app = app_that_asked();
        assert!(app.is_asking_phone());

        let _ = app.finish_history_request("an older request");
        assert!(app.is_asking_phone());

        let _ = app.finish_history_request("request");
        assert!(!app.is_asking_phone());
        assert_eq!(find_gap(&app), None);
    }

    #[test]
    fn a_silent_phone_is_left_alone_until_the_next_connection() {
        let mut app = app_that_asked();

        app.give_up_history_request("request");
        assert!(!app.is_asking_phone());
        assert!(app.history_requests.unanswered_chats.contains(FRIEND));

        // the messages are still missing, so a later connection can try again
        assert!(find_gap(&app).is_some());
    }
}
