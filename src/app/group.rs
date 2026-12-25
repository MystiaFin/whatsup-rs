use iced::Task;

use super::{App, Message};
use crate::whatsapp::{self, Group};

impl App {
    // the server only tells about a group when it is asked
    pub(super) fn load_open_group(&self) -> Task<Message> {
        let (Some(chat), Some(client)) = (&self.open_chat, &self.client) else {
            return Task::none();
        };

        if !chat.is_group || !self.is_online() {
            return Task::none();
        }

        let id = chat.id.clone();
        let load = whatsapp::load_group(client.clone(), self.store.clone(), id.clone());

        Task::perform(load, move |result| Message::GroupLoaded(id.clone(), result))
    }

    pub(super) fn finish_group_load(&mut self, id: &str, result: Result<Group, String>) {
        // another chat can be open by now
        let Some(chat) = self.open_chat.as_mut().filter(|chat| chat.id == id) else {
            return;
        };

        match result {
            Ok(group) => chat.group = Some(group),
            Err(error) => log::warn!("failed to load a group: {error}"),
        }
    }
}
