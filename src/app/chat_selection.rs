use std::collections::BTreeSet;

use iced::Task;

use super::{App, Dialog, Layer, Message};
use crate::store::Chat;
use crate::whatsapp::ChatChange;

#[derive(Debug, Clone)]
pub enum ChatSelectionMessage {
    Start,
    Toggle(String),
    Stop,
    MarkRead,
    MarkUnread,
    Archive,
    Unarchive,
    // asks first
    AskDelete,
    Delete(Vec<String>),
}

impl App {
    pub(super) fn update_chat_selection(&mut self, message: ChatSelectionMessage) -> Task<Message> {
        self.layer = None;

        let ids = self.selected_chats().iter().map(|chat| chat.id.clone()).collect();

        match message {
            ChatSelectionMessage::Start => {
                self.chat_selection = Some(BTreeSet::new());

                return Task::none();
            }
            ChatSelectionMessage::Toggle(id) => {
                self.toggle_chat(id);

                return Task::none();
            }
            ChatSelectionMessage::AskDelete => {
                self.layer = Some(Layer::Dialog(Dialog::DeleteChats(ids)));

                return Task::none();
            }
            ChatSelectionMessage::Stop => {}
            ChatSelectionMessage::MarkRead => {
                return self.change_selected(ids, ChatChange::mark_read, "Could not mark every chat as read");
            }
            ChatSelectionMessage::MarkUnread => {
                return self.change_selected(
                    ids,
                    ChatChange::mark_unread,
                    "Could not mark every chat as unread",
                );
            }
            ChatSelectionMessage::Archive => {
                return self.change_selected(ids, |chat| chat.archive(true), "Could not archive every chat");
            }
            ChatSelectionMessage::Unarchive => {
                return self.change_selected(
                    ids,
                    |chat| chat.archive(false),
                    "Could not take every chat out of the archive",
                );
            }
            ChatSelectionMessage::Delete(ids) => return self.delete_chats(ids),
        }

        self.chat_selection = None;

        Task::none()
    }

    // in the order of the list, one that is gone by now does not count
    pub fn selected_chats(&self) -> Vec<&Chat> {
        let Some(selection) = &self.chat_selection else {
            return Vec::new();
        };

        self.chats.iter().filter(|chat| selection.contains(&chat.id)).collect()
    }

    // a group i am still in would come back with its next message
    pub fn can_delete_selected(&self) -> bool {
        let selected = self.selected_chats();

        !selected.is_empty() && selected.iter().all(|chat| can_be_deleted(chat))
    }

    fn toggle_chat(&mut self, id: String) {
        let Some(selection) = &mut self.chat_selection else {
            return;
        };

        let was_selected = selection.remove(&id);

        if !was_selected {
            selection.insert(id);
        }
    }

    fn change_selected<Change, Answer>(
        &mut self,
        ids: Vec<String>,
        change: Change,
        failure: &'static str,
    ) -> Task<Message>
    where
        Change: Fn(ChatChange) -> Answer + Send + 'static,
        Answer: Future<Output = Result<(), Box<dyn std::error::Error + Send + Sync>>> + Send + 'static,
    {
        if self.is_online() {
            self.chat_selection = None;
        }

        self.change_chats(ids, change, failure)
    }

    fn delete_chats(&mut self, ids: Vec<String>) -> Task<Message> {
        let open_id = self.open_chat.as_ref().map(|chat| &chat.id);

        if self.is_online() && open_id.is_some_and(|id| ids.contains(id)) {
            self.close_chat();
        }

        self.change_selected(ids, ChatChange::delete, "Could not delete every chat")
    }
}

fn can_be_deleted(chat: &Chat) -> bool {
    !chat.is_group() || chat.has_left
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::layers::tests::{FRIEND, app_with_open_chat};

    fn send(app: &mut App, message: ChatSelectionMessage) {
        let _ = app.update(Message::SelectChats(message));
    }

    #[test]
    fn chats_are_only_deleted_after_a_question() {
        let mut app = app_with_open_chat();
        send(&mut app, ChatSelectionMessage::Start);
        assert!(!app.can_delete_selected());

        send(&mut app, ChatSelectionMessage::Toggle(FRIEND.into()));
        assert_eq!(app.selected_chats().len(), 1);

        send(&mut app, ChatSelectionMessage::AskDelete);
        let Some(Layer::Dialog(Dialog::DeleteChats(ids))) = &app.layer else {
            panic!("it asks first");
        };
        assert_eq!(ids, &[FRIEND]);

        // the question goes first, then the marks
        let _ = app.update(Message::Escape);
        assert!(app.chat_selection.is_some());
        let _ = app.update(Message::Escape);
        assert!(app.chat_selection.is_none());
    }
}
