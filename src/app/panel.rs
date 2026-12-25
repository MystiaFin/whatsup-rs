use iced::Task;
use iced::widget::operation;

use super::{App, CHAT_SEARCH, Filter, Message, Search};

// what stands to the right of the open chat
pub enum Panel {
    Search(Search),
}

impl App {
    pub(super) fn show_chat_search(&mut self) -> Task<Message> {
        if self.open_chat.is_none() {
            return Task::none();
        }

        if !matches!(self.panel, Some(Panel::Search(_))) {
            self.panel = Some(Panel::Search(Search::default()));
        }

        operation::focus(CHAT_SEARCH)
    }

    /// Escape takes back one thing at a time.
    pub(super) fn step_back(&mut self) {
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
