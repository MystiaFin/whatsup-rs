use iced::Task;

use super::{App, Dialog, Layer, Message};
use crate::whatsapp::{self, ContactCard, Forward};

// the same limit as whatsapp
pub const MOST_CHATS: usize = 5;

#[derive(Debug, Clone, Default)]
pub struct ForwardDialog {
    pub ids: Vec<String>,
    // someone whose number is sent instead of messages
    pub contact: Option<ContactCard>,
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
    // the copies are in their chats and only have to be sent
    Written(Result<(), String>),
}

impl ForwardDialog {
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

    pub(super) fn share_contact(&mut self, id: &str) {
        let (Some(name), Some(number)) = (self.name_of(id), id.strip_suffix("@s.whatsapp.net")) else {
            return;
        };
        let contact = ContactCard {
            name: String::from(name.trim_start_matches('~')),
            number: String::from(number),
        };

        self.layer = Some(Layer::Dialog(Dialog::Forward(ForwardDialog {
            contact: Some(contact),
            ..ForwardDialog::default()
        })));
    }

    pub(super) fn update_forward(&mut self, message: ForwardMessage) -> Task<Message> {
        if let ForwardMessage::Written(result) = message {
            return self.finish_forward(result);
        }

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
            ForwardMessage::Written(_) => {}
        }

        Task::none()
    }

    fn finish_forward(&mut self, result: Result<(), String>) -> Task<Message> {
        if let Err(error) = result {
            log::warn!("failed to forward: {error}");
            self.show_toast("Not everything was forwarded");
        }

        self.reload();

        self.send_everything_unsent()
    }

    fn send_forward(&mut self, dialog: ForwardDialog) -> Task<Message> {
        // a contact comes from nowhere
        let from_chat = self.open_chat.as_ref().map(|chat| chat.id.clone()).unwrap_or_default();

        if dialog.to_chats.is_empty() {
            return Task::none();
        }

        let is_contact = dialog.contact.is_some();
        let forward = Forward {
            from_chat,
            ids: dialog.ids,
            contact: dialog.contact,
            to_chats: dialog.to_chats,
            note: String::from(dialog.note.trim()),
        };
        let write = whatsapp::forward(self.store.clone(), forward);

        self.layer = None;
        self.stop_selecting();
        self.show_toast(if is_contact { "Sending contact" } else { "Forwarding" });

        Task::perform(write, |result| Message::Forward(ForwardMessage::Written(result)))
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
