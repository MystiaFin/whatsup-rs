use std::collections::HashSet;

use iced::Task;

use super::{App, Message};
use crate::whatsapp;

#[derive(Debug, Clone)]
pub enum BlockingMessage {
    Loaded(Result<HashSet<String>, String>),
    // who, whether they are blocked now, and what whatsapp said
    Changed(String, bool, Result<(), String>),
}

impl App {
    // none for a group, for myself and while nobody knows
    pub fn is_blocked(&self, id: &str) -> Option<bool> {
        let is_person = !id.ends_with("@g.us") && self.own_id.as_deref() != Some(id);

        self.blocked
            .as_ref()
            .filter(|_| is_person)
            .map(|blocked| blocked.contains(id))
    }

    pub(super) fn load_blocked(&self) -> Task<Message> {
        let Some(client) = self.online_client() else {
            return Task::none();
        };

        let load = whatsapp::load_blocked(client, self.store.clone());

        Task::perform(load, |result| Message::Blocking(BlockingMessage::Loaded(result)))
    }

    pub(super) fn set_blocked(&mut self, id: String, is_blocked: bool) -> Task<Message> {
        let Some(client) = self.online_client() else {
            return self.say_offline();
        };

        let change = whatsapp::set_blocked(client, id.clone(), is_blocked);

        Task::perform(change, move |result| {
            Message::Blocking(BlockingMessage::Changed(id.clone(), is_blocked, result))
        })
    }

    pub(super) fn update_blocking(&mut self, message: BlockingMessage) {
        match message {
            BlockingMessage::Loaded(Ok(blocked)) => self.blocked = Some(blocked),
            BlockingMessage::Loaded(Err(error)) => {
                log::warn!("failed to load who is blocked: {error}");
            }
            BlockingMessage::Changed(id, is_blocked, Ok(())) => {
                let blocked = self.blocked.get_or_insert_default();

                if is_blocked {
                    blocked.insert(id);
                } else {
                    blocked.remove(&id);
                }
            }
            BlockingMessage::Changed(_, true, Err(error)) => {
                self.show_failure("Could not block this contact", error);
            }
            BlockingMessage::Changed(_, false, Err(error)) => {
                self.show_failure("Could not unblock this contact", error);
            }
        }
    }
}
