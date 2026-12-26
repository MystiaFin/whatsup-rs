use iced::Task;

use super::{App, Dialog, InfoMessage, Layer, Menu, Message, message_menu};
use crate::store::Chat;
use crate::whatsapp::ChatChange;

const HOUR: i64 = 60 * 60;
// the same limit as whatsapp
const MOST_PINNED: usize = 3;

// seconds, none for ever
pub const MUTE_TIMES: [(&str, Option<i64>); 3] = [
    ("8 hours", Some(8 * HOUR)),
    ("1 week", Some(7 * 24 * HOUR)),
    ("Always", None),
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChatAction {
    ShowInfo,
    Select,
    Close,
    Pin,
    Unpin,
    Archive,
    Unarchive,
    ChooseMuteTime,
    // seconds, none for ever
    Mute(Option<i64>),
    Unmute,
    MarkRead,
    MarkUnread,
    Block,
    Unblock,
    Clear,
    Delete,
    LeaveGroup,
}

impl ChatAction {
    // what cannot be taken back, or changes what others can do
    pub fn asks_first(self) -> bool {
        use ChatAction::{Block, Clear, Delete, LeaveGroup};

        matches!(self, Block | Clear | Delete | LeaveGroup)
    }
}

// what the menu of a row in the list offers, from top to bottom
pub fn row_actions(chat: &Chat, is_blocked: Option<bool>, now: i64) -> Vec<ChatAction> {
    let mut actions = vec![
        if chat.is_archived { ChatAction::Unarchive } else { ChatAction::Archive },
        mute_action(chat, now),
    ];

    // an archived chat cannot be pinned
    if chat.is_pinned {
        actions.push(ChatAction::Unpin);
    } else if !chat.is_archived {
        actions.push(ChatAction::Pin);
    }

    actions.push(if chat.is_unread() {
        ChatAction::MarkRead
    } else {
        ChatAction::MarkUnread
    });
    actions.extend(last_actions(chat, is_blocked));

    actions
}

// what the menu above the open chat offers
pub fn open_chat_actions(
    // none for someone without a chat in the list
    chat: Option<&Chat>,
    is_blocked: Option<bool>,
    now: i64,
) -> Vec<ChatAction> {
    let mut actions = vec![ChatAction::ShowInfo];

    let Some(chat) = chat else {
        actions.push(ChatAction::Close);
        actions.extend(block_action(is_blocked));

        return actions;
    };

    actions.extend([ChatAction::Select, mute_action(chat, now), ChatAction::Close]);
    actions.extend(last_actions(chat, is_blocked));

    actions
}

// the lower half of every menu and of the page about a chat
pub fn last_actions(chat: &Chat, is_blocked: Option<bool>) -> Vec<ChatAction> {
    let mut actions = Vec::new();

    actions.extend(block_action(is_blocked));
    actions.push(ChatAction::Clear);

    // the chat would come back with the next message of a group i am still in
    actions.push(if chat.is_group() && !chat.has_left {
        ChatAction::LeaveGroup
    } else {
        ChatAction::Delete
    });

    actions
}

pub fn mute_action(chat: &Chat, now: i64) -> ChatAction {
    if chat.muted_until > now {
        ChatAction::Unmute
    } else {
        ChatAction::ChooseMuteTime
    }
}

pub fn block_action(is_blocked: Option<bool>) -> Option<ChatAction> {
    is_blocked.map(|is_blocked| {
        if is_blocked {
            ChatAction::Unblock
        } else {
            ChatAction::Block
        }
    })
}

impl App {
    pub fn chat(&self, id: &str) -> Option<&Chat> {
        self.chats.iter().find(|chat| chat.id == id)
    }

    pub(super) fn act_on_chat(&mut self, id: String, action: ChatAction) -> Task<Message> {
        // it can have moved to a new id since the menu opened
        let id = self.store.resolve(&id).unwrap_or(id);
        let layer = self.layer.take();
        let was_asked = matches!(layer, Some(Layer::Dialog(Dialog::Chat { .. })));

        if action.asks_first() && !was_asked {
            self.layer = Some(Layer::Dialog(Dialog::Chat { id, action }));

            return Task::none();
        }

        match action {
            ChatAction::ShowInfo => self.update_info(InfoMessage::Open(id)),
            ChatAction::Select => {
                self.start_selecting(None);

                Task::none()
            }
            ChatAction::Close => {
                self.close_chat();

                Task::none()
            }
            ChatAction::Pin => self.pin_chat(id),
            ChatAction::Unpin => {
                self.change_chat(id, |change| change.pin(false), "Could not unpin the chat")
            }
            ChatAction::Archive => {
                self.change_chat(id, |change| change.archive(true), "Could not archive the chat")
            }
            ChatAction::Unarchive => self.change_chat(
                id,
                |change| change.archive(false),
                "Could not take the chat out of the archive",
            ),
            ChatAction::ChooseMuteTime => {
                if let Some(Layer::Menu { at, .. }) = layer {
                    self.open_menu(Menu::MuteTime(id), at);
                }

                Task::none()
            }
            ChatAction::Mute(seconds) => {
                let now = chrono::Utc::now().timestamp();
                let until = seconds.map_or(i64::MAX, |seconds| now + seconds);

                self.change_chat(id, move |change| change.mute(until), "Could not mute the chat")
            }
            ChatAction::Unmute => {
                self.change_chat(id, |change| change.mute(0), "Could not unmute the chat")
            }
            ChatAction::MarkRead => {
                self.change_chat(id, ChatChange::mark_read, "Could not mark the chat as read")
            }
            ChatAction::MarkUnread => self.change_chat(
                id,
                ChatChange::mark_unread,
                "Could not mark the chat as unread",
            ),
            ChatAction::Block => self.set_blocked(id, true),
            ChatAction::Unblock => self.set_blocked(id, false),
            ChatAction::Clear => {
                self.change_chat(id, ChatChange::clear, "Could not clear the chat")
            }
            ChatAction::Delete => self.delete_chat(id),
            ChatAction::LeaveGroup => {
                self.change_chat(id, ChatChange::leave_group, "Could not leave the group")
            }
        }
    }

    fn pin_chat(&mut self, id: String) -> Task<Message> {
        let pinned_count = self.chats.iter().filter(|chat| chat.is_pinned).count();

        if pinned_count >= MOST_PINNED {
            self.show_toast("Only 3 chats can be pinned. Unpin one of them first.");

            return Task::none();
        }

        self.change_chat(id, |change| change.pin(true), "Could not pin the chat")
    }

    fn delete_chat(&mut self, id: String) -> Task<Message> {
        let is_open = self.open_chat.as_ref().is_some_and(|chat| chat.id == id);

        if is_open && self.is_online() {
            self.close_chat();
        }

        self.change_chat(id, ChatChange::delete, "Could not delete the chat")
    }

    // one after the other, whatsapp slows down a burst
    pub(super) fn mark_all_read(&mut self) -> Task<Message> {
        self.layer = None;

        let mut changes = Vec::new();

        for chat in &self.chats {
            if !chat.is_unread() {
                continue;
            }

            let Some(change) = self.chat_change(chat.id.clone()) else {
                return self.say_offline();
            };

            changes.push(change);
        }

        let mark_all = async move {
            for change in changes {
                change.mark_read().await?;
            }

            Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
        };

        Task::perform(mark_all, |result| {
            message_menu::report("Could not mark every chat as read", result)
        })
    }

    // whatsapp has to agree first, so nothing shows before the answer
    fn change_chat<Change, Answer, Error>(
        &mut self,
        id: String,
        start: Change,
        failure: &'static str,
    ) -> Task<Message>
    where
        Change: FnOnce(ChatChange) -> Answer,
        Answer: Future<Output = Result<(), Error>> + Send + 'static,
        Error: std::fmt::Display + Send + 'static,
    {
        let Some(change) = self.chat_change(id) else {
            return self.say_offline();
        };

        Task::perform(start(change), move |result| {
            message_menu::report(failure, result)
        })
    }

    // none while offline
    fn chat_change(&self, id: String) -> Option<ChatChange> {
        Some(ChatChange {
            client: self.online_client()?,
            store: self.store.clone(),
            chat: id,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::layers::tests::{FRIEND, app_with_open_chat};

    #[test]
    fn what_destroys_or_leaves_asks_first() {
        for action in [
            ChatAction::Clear,
            ChatAction::Delete,
            ChatAction::Block,
            ChatAction::LeaveGroup,
        ] {
            let mut app = app_with_open_chat();
            let press = || Message::ActOnChat(String::from(FRIEND), action);
            let _ = app.update(press());
            assert!(matches!(app.layer, Some(Layer::Dialog(Dialog::Chat { .. }))));

            // the answer in the dialog goes through, here only to find no connection
            let _ = app.update(press());
            assert!(app.layer.is_none());
            assert!(app.toast.is_some());
        }
    }

    #[test]
    fn a_menu_offers_what_fits_the_chat() {
        let app = app_with_open_chat();
        let friend = app.chats[0].clone();
        let actions = row_actions(&friend, Some(true), 0);
        assert!(actions.contains(&ChatAction::Unblock));
        assert!(actions.contains(&ChatAction::Delete));

        // nobody knows yet whether the person is blocked
        let actions = row_actions(&friend, None, 0);
        assert!(!actions.contains(&ChatAction::Block));

        let mut group = Chat {
            id: String::from("5@g.us"),
            is_archived: true,
            ..friend
        };
        let actions = row_actions(&group, None, 0);
        assert!(actions.contains(&ChatAction::LeaveGroup));
        assert!(!actions.contains(&ChatAction::Delete));
        assert!(!actions.contains(&ChatAction::Pin));

        group.has_left = true;
        assert!(row_actions(&group, None, 0).contains(&ChatAction::Delete));
    }
}
