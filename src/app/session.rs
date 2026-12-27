use std::sync::Arc;

use iced::Task;
use iced::widget::qr_code;
use whatsapp_rust::Client;

use super::activity::Activities;
use super::{App, HistoryRequests, Lock, Message, Search};
use crate::whatsapp::{Command, Incoming, StopReason, Update};

pub enum Screen {
    Waiting,
    QrCode(qr_code::Data),
    Stopped(StopReason),
    Chats,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Connection {
    Connecting,
    Syncing,
    Online,
    Offline,
}

impl App {
    pub fn is_online(&self) -> bool {
        matches!(self.connection, Connection::Online | Connection::Syncing)
    }

    // none while offline
    pub(super) fn online_client(&self) -> Option<Arc<Client>> {
        self.client.clone().filter(|_| self.is_online())
    }

    pub(super) fn apply(&mut self, update: Update) -> Task<Message> {
        match update {
            Update::Ready(commands) => self.commands = Some(commands),
            Update::Client(client) => {
                self.client = Some(client);
                self.learn_own_id();
            }

            Update::QrCode(code) => match qr_code::Data::new(&code) {
                Ok(data) => self.screen = Screen::QrCode(data),
                Err(error) => {
                    log::error!("failed to draw the QR code: {error}");
                    self.screen = Screen::Stopped(StopReason::CouldNotStart);
                }
            },
            Update::Paired => {
                self.forget_lock();
                self.screen = Screen::Chats;
                self.expect_history(None);
            }
            Update::AccountChanged => self.forget_chats(),
            Update::Connected => {
                self.screen = Screen::Chats;
                self.connection = match self.first_load {
                    Some(_) => Connection::Syncing,
                    None => Connection::Online,
                };
                self.learn_own_id();
                self.announce_presence();

                // an answer from before does not come any more
                self.history_requests = HistoryRequests::default();

                return Task::batch([
                    self.restart_media(),
                    self.send_everything_unsent(),
                    self.delete_everything_hidden(),
                    self.mark_open_chat_read(),
                    self.load_open_group(),
                    self.load_blocked(),
                    self.load_own_username(),
                    self.fetch_waiting_avatars(),
                    self.wait_for_quiet(),
                ]);
            }
            Update::Disconnected => {
                self.connection = Connection::Offline;
                self.activities = Activities::default();
            }
            Update::OwnNameKnown => self.announce_presence(),
            Update::Stopped(reason) => {
                self.connection = Connection::Offline;
                self.screen = Screen::Stopped(reason);
            }

            Update::ChatsChanged => self.reload(),
            Update::HistoryStarted(percent) => self.expect_history(percent),
            Update::HistoryImported { is_complete } => {
                if !is_complete {
                    self.show_toast("Some messages could not be loaded");
                }

                self.reload();

                return self.wait_for_quiet();
            }
            Update::HistoryAnswered(id) => self.finish_history_request(&id),
            Update::AvatarChanged(id) => {
                return Task::batch([self.reload_info_picture(&id), self.reload_avatar(id)]);
            }
            Update::Activity(change) => return self.notice_activity(change),
            Update::Presence(person, presence) => self.notice_presence(&person, presence),
            Update::NewMessage(incoming) => return self.receive(incoming),
            Update::CallOffered(offer) => return self.receive_call(offer),
            Update::CallWithdrawn(id) => {
                self.withdraw_call(&id);
                self.reload();
            }
            Update::Closed => return self.exit(),
        }

        Task::none()
    }

    // the chats stay, the same number can come back
    pub(super) fn start_over(&mut self, command: Command) {
        self.screen = Screen::Waiting;
        self.connection = Connection::Connecting;
        self.layer = None;
        self.viewer = None;
        self.sound = None;
        self.new_voice = None;
        self.first_load = None;
        self.blocked = None;
        self.history_requests = HistoryRequests::default();
        self.command(command);
    }

    // another number was linked, nothing of the old one may stay on screen
    fn forget_chats(&mut self) {
        self.open_chat = None;
        self.search = Search::default();
        self.chat_selection = None;
        self.side = None;
        self.panel = None;
        self.layer = None;
        self.viewer = None;
        self.sound = None;
        self.new_voice = None;
        self.pending_deletion = None;
        self.drafts.clear();
        self.stickers.clear();
        self.photos.clear();
        self.quote_pictures.clear();
        self.own_username = None;
        self.avatars.clear();
        self.waiting_avatars.clear();
        self.lock = Lock::load(&self.store);
        self.reload();
    }

    // Unknown until this device is linked.
    fn learn_own_id(&mut self) {
        let phone = self.client.as_ref().and_then(|client| client.pn());

        self.own_id = phone.map(|phone| phone.to_non_ad_string());
    }

    // the phone only rings while nobody sits in front of this window
    pub(super) fn announce_presence(&mut self) {
        if !self.is_online() {
            return;
        }

        // nobody writes who is not there
        if !self.is_looked_at() {
            let _ = self.follow_own_activity();
        }

        self.command(Command::SetAvailable(self.is_looked_at()));
    }

    pub(super) fn command(&self, command: Command) -> bool {
        let Some(commands) = &self.commands else {
            return false;
        };

        commands.try_send(command).is_ok()
    }

    fn receive(&mut self, incoming: Incoming) -> Task<Message> {
        self.end_activity(&incoming.chat);
        self.reload();

        let is_open = self
            .open_chat
            .as_ref()
            .is_some_and(|chat| chat.id == incoming.chat);

        if is_open && self.is_looked_at() {
            return self.mark_open_chat_read();
        }

        // whoever looks at the window sees the chat move to the top
        if !self.is_looked_at() && !incoming.muted {
            self.notify(incoming);
        }

        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use iced::window;
    use std::path::Path;
    use std::sync::Arc;
    use tokio::sync::mpsc;

    #[test]
    fn i_am_only_available_in_front_of_the_window() {
        let store = Arc::new(Store::open(Path::new(":memory:")).expect("failed to open store"));
        let (mut app, _) = App::new(store);
        let (commands, mut inbox) = mpsc::channel(8);

        for update in [Update::Ready(commands), Update::Connected] {
            let _ = app.update(Message::WhatsApp(update));
        }

        for event in [window::Event::Focused, window::Event::Unfocused] {
            let _ = app.update(Message::Window(event));
        }

        // nothing can be said without a connection
        let _ = app.update(Message::WhatsApp(Update::Disconnected));
        let _ = app.update(Message::Window(window::Event::Focused));

        let mut announced = Vec::new();

        while let Ok(command) = inbox.try_recv() {
            announced.push(command);
        }

        assert!(matches!(
            announced[..],
            [
                Command::SetAvailable(false),
                Command::SetAvailable(true),
                Command::SetAvailable(false),
            ]
        ));
    }
}
