use iced::Point;

use super::{App, Filter, ForwardDialog, Message, Search};
use crate::store::Reactor;

// lies over the window, one at a time
#[derive(Debug, Clone)]
pub enum Layer {
    Menu { menu: Menu, at: Point },
    Dialog(Dialog),
}

// the text is the id of a message in the open chat
#[derive(Debug, Clone, PartialEq)]
pub enum Menu {
    Message(String),
    // only the emojis
    React(String),
    PinTime(String),
    // who gave which emoji
    Reactors {
        id: String,
        reactors: Vec<Reactor>,
    },
}

#[derive(Debug, Clone)]
pub enum Dialog {
    // ids of messages in the open chat
    Delete(Vec<String>),
    ReportMessage(String),
    Forward(ForwardDialog),
}

impl App {
    pub(super) fn open_menu(&mut self, menu: Menu, at: Point) {
        self.layer = Some(Layer::Menu { menu, at });
    }

    // one thing at a time, the one on top first
    pub(super) fn step_back(&mut self) {
        if self.layer.take().is_some() {
            return;
        }

        if self.stop_selecting() || self.stop_answering() {
            return;
        }

        if self.panel.take().is_some() {
            return;
        }

        if !self.search.text.is_empty() {
            self.search = Search::default();

            return;
        }

        if self.open_chat.take().is_some() {
            self.stickers.clear();
            self.photos.clear();

            return;
        }

        self.filter = Filter::All;
    }
}

pub fn open_menu(menu: Menu) -> impl Fn(Point) -> Message {
    move |at| Message::OpenMenu(menu.clone(), at)
}
