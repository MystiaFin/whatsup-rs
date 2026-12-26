use iced::Task;

use super::{App, Filter, Message};
use crate::notification::{Notice, Press};
use crate::whatsapp::Incoming;

impl App {
    // of the window, with how many chats are unread
    pub fn title(&self) -> String {
        match self.unread_chats() {
            0 => String::from("Whatsup"),
            count => format!("({count}) Whatsup"),
        }
    }

    pub fn unread_chats(&self) -> usize {
        self.chats.iter().filter(|chat| Filter::Unread.allows(chat)).count()
    }

    pub(super) fn notify(&mut self, incoming: Incoming) {
        if !self.has_notifications {
            return;
        }

        self.notified_chats.insert(incoming.chat.clone());
        self.notifier.show(self.describe(incoming));
    }

    // behind the app lock only that there is something
    pub(super) fn describe(&self, incoming: Incoming) -> Notice {
        if self.lock.is_closed {
            return Notice {
                chat: incoming.chat,
                title: String::from("Whatsup"),
                body: String::from("New message"),
                picture: None,
            };
        }

        let avatar = self.store.avatar(&incoming.chat).unwrap_or_else(|error| {
            log::error!("failed to look for a profile picture: {error}");

            None
        });

        Notice {
            chat: incoming.chat,
            title: incoming.title,
            body: incoming.body,
            picture: avatar.and_then(|avatar| avatar.path),
        }
    }

    // read here or on the phone, so there is nothing left to tell
    pub(super) fn close_read_notifications(&mut self) {
        let chats = &self.chats;
        let is_unread = |id: &String| chats.iter().any(|chat| chat.id == *id && chat.unread > 0);

        for chat in self.notified_chats.extract_if(|id| !is_unread(id)) {
            self.notifier.close(chat);
        }
    }

    pub(super) fn open_notified(&mut self, press: Press) -> Task<Message> {
        if self.lock.is_closed {
            return self.raise_window(press.token);
        }

        // the chat can have moved to a new id since
        let chat = self.store.resolve(&press.chat).unwrap_or(press.chat);

        Task::batch([self.raise_window(press.token), self.open(chat)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::layers::tests::{FRIEND, app_with_open_chat};

    #[test]
    fn a_notification_stays_until_its_chat_is_read() {
        let mut app = app_with_open_chat();
        app.store.set_unread(FRIEND, 2).expect("failed to write");
        app.reload();
        assert_eq!(app.title(), "(1) Whatsup");

        app.notify(Incoming {
            chat: FRIEND.into(),
            title: String::from("Ana Example"),
            body: String::from("halo"),
            muted: false,
        });
        app.reload();
        assert!(app.notified_chats.contains(FRIEND));

        app.store.set_unread(FRIEND, 0).expect("failed to write");
        app.reload();
        assert!(app.notified_chats.is_empty());
        assert_eq!(app.title(), "Whatsup");
    }
}
