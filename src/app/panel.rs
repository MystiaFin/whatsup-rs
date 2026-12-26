use iced::Task;
use iced::widget::operation;

use super::{App, CHAT_SEARCH, Info, Message, Search};
use crate::store::Receiver;

// what stands to the right of the open chat
pub enum Panel {
    Search(Search),
    Info(Box<Info>),
    // who got one of my messages
    MessageInfo {
        id: String,
        receivers: Vec<Receiver>,
    },
}

impl App {
    pub(super) fn show_message_info(&mut self, id: String) {
        self.panel = Some(Panel::MessageInfo {
            id,
            receivers: Vec::new(),
        });
        self.reload();
    }

    // what the panel shows changes with every receipt
    pub(super) fn reload_panel(&mut self) -> rusqlite::Result<()> {
        let (Some(chat), Some(panel)) = (&self.open_chat, &mut self.panel) else {
            return Ok(());
        };

        match panel {
            Panel::Search(_) => {}
            Panel::Info(info) => {
                // moves to a new id once the phone number is known, like the chat
                info.id = self.store.resolve(&info.id)?;
                info.name = self.store.chat_name(&info.id)?;
                info.gather(&self.store)?;
            }
            Panel::MessageInfo { id, receivers } => {
                *receivers = self.store.receivers(&chat.id, id)?;
            }
        }

        Ok(())
    }

    pub(super) fn show_chat_search(&mut self) -> Task<Message> {
        if self.open_chat.is_none() {
            return Task::none();
        }

        if !matches!(self.panel, Some(Panel::Search(_))) {
            self.panel = Some(Panel::Search(Search::default()));
        }

        operation::focus(CHAT_SEARCH)
    }
}
