use iced::{Task, window};

use super::{App, Message};
use crate::arrivals::{self, Arrival};
use crate::whatsapp::PictureSource;

impl App {
    pub(super) fn watch_arrivals(&mut self, window: window::Id) -> Task<Message> {
        let (clipboard, arrivals) = arrivals::watch(window);
        self.clipboard = Some(clipboard);

        arrivals.map(Message::Arrived)
    }

    // what is not text, the field has taken the text already
    pub(super) fn paste(&self) -> Task<Message> {
        match &self.clipboard {
            Some(clipboard) => clipboard.paste().map(Message::Arrived),
            None => Task::none(),
        }
    }

    pub(super) fn receive_arrival(&mut self, arrival: Arrival) -> Task<Message> {
        if let Arrival::Hovered(are_hovered) = arrival {
            self.files_are_hovered = are_hovered;

            return Task::none();
        }

        self.files_are_hovered = false;

        // nothing opens below a question that still waits for its answer
        if self.layer.is_some() {
            return Task::none();
        }

        let Some(chat) = self.open_chat.as_ref().map(|chat| chat.id.clone()) else {
            return Task::none();
        };

        let sources = match arrival {
            Arrival::Hovered(_) => return Task::none(),
            Arrival::Files(files) => files.into_iter().map(PictureSource::File).collect(),
            Arrival::Picture(bytes) => vec![PictureSource::Bytes(bytes)],
        };

        self.add_pictures(chat, sources)
    }

    // the window is about to close, and nothing may look at its connection after that
    pub(super) fn exit(&mut self) -> Task<Message> {
        self.clipboard = None;

        iced::exit()
    }
}
