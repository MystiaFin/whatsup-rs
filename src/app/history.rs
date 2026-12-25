use std::collections::HashSet;
use std::time::Duration;

use iced::Task;

use super::{App, Message, OpenChat};
use super::chat::PAGE_SIZE;
use crate::store::HistoryAnchor;
use crate::whatsapp;

// what WhatsApp Web asks for at a time
const MESSAGES_PER_REQUEST: u32 = 50;
// the phone can be switched off
const ANSWER_LIMIT: Duration = Duration::from_secs(30);

// where the messages before the first one on screen are
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OlderMessages {
    Stored,
    OnPhone,
    OnTheirWay,
    PhoneIsSilent,
    None,
}

// messages from before this device was linked, only the phone has them
#[derive(Default)]
pub struct HistoryRequests {
    // one at a time, the phone does the work
    running: Option<HistoryRequest>,
    // chats the phone did not answer for
    unanswered_chats: HashSet<String>,
    // chats the phone has nothing older for
    complete_chats: HashSet<String>,
}

struct HistoryRequest {
    id: String,
    chat: String,
    anchor: HistoryAnchor,
}

impl App {
    pub fn older_messages(&self, open: &OpenChat) -> OlderMessages {
        let requests = &self.history_requests;

        if open.has_older {
            return OlderMessages::Stored;
        }

        if open.messages.is_empty() || requests.complete_chats.contains(&open.id) {
            return OlderMessages::None;
        }

        if requests.running.as_ref().is_some_and(|request| request.chat == open.id) {
            return OlderMessages::OnTheirWay;
        }

        if !self.is_online() {
            return OlderMessages::None;
        }

        if requests.unanswered_chats.contains(&open.id) {
            return OlderMessages::PhoneIsSilent;
        }

        OlderMessages::OnPhone
    }

    pub(super) fn load_older(&mut self) -> Task<Message> {
        let Some(open) = &mut self.open_chat else {
            return Task::none();
        };

        if !open.has_older {
            return self.request_older();
        }

        open.limit += PAGE_SIZE;
        self.reload();

        Task::none()
    }

    fn request_older(&mut self) -> Task<Message> {
        if self.history_requests.running.is_some() || !self.is_online() {
            return Task::none();
        }

        let (Some(open), Some(client)) = (&self.open_chat, &self.client) else {
            return Task::none();
        };

        let Some(anchor) = self.find_anchor(&open.id) else {
            return Task::none();
        };

        let request_id = client.generate_message_id();
        let id = request_id.to_string();
        let ask = whatsapp::request_history(
            client.clone(),
            anchor.clone(),
            MESSAGES_PER_REQUEST,
            request_id,
        );

        self.history_requests.unanswered_chats.remove(&open.id);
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

    fn find_anchor(&self, chat: &str) -> Option<HistoryAnchor> {
        match self.store.oldest_message(chat) {
            Ok(anchor) => anchor,
            Err(error) => {
                log::error!("failed to look for the oldest message: {error}");

                None
            }
        }
    }

    // the messages are already stored
    pub(super) fn finish_history_request(&mut self, id: &str) {
        if let Some(request) = self.take_history_request(id) {
            let has_older = self.find_anchor(&request.chat).as_ref() != Some(&request.anchor);

            if !has_older {
                self.history_requests.complete_chats.insert(request.chat);
            } else if let Some(open) = &mut self.open_chat
                && open.id == request.chat
            {
                open.limit += PAGE_SIZE;
            }
        }

        self.reload();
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
    use crate::app::ChatMessage;
    use crate::app::Connection;
    use crate::store::{NewMessage, Store};
    use std::path::Path;
    use std::sync::Arc;

    const FRIEND: &str = "1@s.whatsapp.net";

    fn add(app: &App, id: &str, sent_at: i64) {
        let message = NewMessage {
            chat: FRIEND.into(),
            id: id.into(),
            sender: FRIEND.into(),
            text: "halo".into(),
            sent_at,
            ..NewMessage::default()
        };

        app.store.add_message(&message).expect("failed to add");
    }

    fn ask(app: &mut App) {
        app.history_requests.running = Some(HistoryRequest {
            id: "request".into(),
            chat: FRIEND.into(),
            anchor: app.find_anchor(FRIEND).expect("the chat has a message"),
        });
    }

    // the open chat has one message, and the phone was asked for older ones
    fn app_that_asked() -> App {
        let store = Arc::new(Store::open(Path::new(":memory:")).expect("failed to open store"));

        // the task would connect, nothing here runs it
        let (mut app, _) = App::new(store);
        add(&app, "B", 10);

        app.connection = Connection::Online;
        let _ = app.update(Message::Chat(ChatMessage::Open(FRIEND.into())));
        assert_eq!(older(&app), OlderMessages::OnPhone);

        ask(&mut app);

        app
    }

    fn older(app: &App) -> OlderMessages {
        app.older_messages(app.open_chat.as_ref().expect("a chat is open"))
    }

    #[test]
    fn the_phone_is_asked_until_it_has_nothing_older() {
        let mut app = app_that_asked();
        assert_eq!(older(&app), OlderMessages::OnTheirWay);

        app.finish_history_request("an older request");
        assert_eq!(older(&app), OlderMessages::OnTheirWay);

        add(&app, "A", 5);
        app.finish_history_request("request");
        assert_eq!(older(&app), OlderMessages::OnPhone);
        assert_eq!(app.open_chat.as_ref().map(|open| open.messages.len()), Some(2));

        ask(&mut app);
        app.finish_history_request("request");
        assert_eq!(older(&app), OlderMessages::None);
    }

    #[test]
    fn a_silent_phone_is_not_the_end_of_the_chat() {
        let mut app = app_that_asked();

        app.give_up_history_request("request");
        assert_eq!(older(&app), OlderMessages::PhoneIsSilent);
    }
}
