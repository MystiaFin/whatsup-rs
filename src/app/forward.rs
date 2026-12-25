use iced::Task;

use super::{App, Dialog, Layer, Message, message_menu};
use crate::store::Chat;
use crate::whatsapp::{self, Forward};

// the same limit as whatsapp
pub const MOST_CHATS: usize = 5;

#[derive(Debug, Clone, Default)]
pub struct ForwardDialog {
    pub ids: Vec<String>,
    pub search: String,
    pub to_chats: Vec<String>,
    pub note: String,
}

#[derive(Debug, Clone)]
pub enum ForwardMessage {
    Search(String),
    Toggle(String),
    Note(String),
    Send,
}

impl ForwardDialog {
    pub fn shows(&self, chat: &Chat) -> bool {
        let wanted = self.search.trim().to_lowercase();

        chat.name.to_lowercase().contains(&wanted)
    }

    fn toggle(&mut self, chat: String) {
        let place = self.to_chats.iter().position(|chosen| *chosen == chat);

        match place {
            Some(place) => {
                self.to_chats.remove(place);
            }
            None if self.to_chats.len() < MOST_CHATS => self.to_chats.push(chat),
            None => {}
        }
    }
}

impl App {
    pub(super) fn start_forward(&mut self, ids: Vec<String>) {
        self.layer = Some(Layer::Dialog(Dialog::Forward(ForwardDialog {
            ids,
            ..ForwardDialog::default()
        })));
    }

    pub(super) fn update_forward(&mut self, message: ForwardMessage) -> Task<Message> {
        let Some(Layer::Dialog(Dialog::Forward(dialog))) = &mut self.layer else {
            return Task::none();
        };

        match message {
            ForwardMessage::Search(text) => dialog.search = text,
            ForwardMessage::Toggle(chat) => dialog.toggle(chat),
            ForwardMessage::Note(text) => dialog.note = text,
            ForwardMessage::Send => {
                let dialog = dialog.clone();

                return self.send_forward(dialog);
            }
        }

        Task::none()
    }

    fn send_forward(&mut self, dialog: ForwardDialog) -> Task<Message> {
        if !self.is_online() {
            return self.say_offline();
        }

        let (Some(chat), Some(client)) = (&self.open_chat, &self.client) else {
            return Task::none();
        };

        if dialog.to_chats.is_empty() {
            return Task::none();
        }

        let forward = Forward {
            from_chat: chat.id.clone(),
            ids: dialog.ids,
            to_chats: dialog.to_chats,
            note: String::from(dialog.note.trim()),
        };
        let send = whatsapp::forward(client.clone(), self.store.clone(), forward);

        self.layer = None;
        self.stop_selecting();
        self.show_toast("Forwarding");

        Task::perform(send, |result| {
            message_menu::report("Not everything was forwarded", result)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_more_than_five_chats_can_be_chosen() {
        let mut dialog = ForwardDialog::default();

        for number in 0..7 {
            dialog.toggle(format!("{number}@s.whatsapp.net"));
        }

        assert_eq!(dialog.to_chats.len(), MOST_CHATS);

        dialog.toggle(String::from("0@s.whatsapp.net"));
        assert_eq!(dialog.to_chats.len(), MOST_CHATS - 1);
    }
}
