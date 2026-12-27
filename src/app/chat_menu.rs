use iced::Task;

use super::{App, Dialog, InfoMessage, Layer, Menu, Message, can_be_answered, message_menu};
use crate::store::{self, Chat};
use crate::whatsapp::{ChatChange, ReportedFrom};

type Problem = Box<dyn std::error::Error + Send + Sync>;

const HOUR: i64 = 60 * 60;
// the same limit as whatsapp
const MOST_PINNED: usize = 3;

// seconds, none for ever
pub const MUTE_TIMES: [(&str, Option<i64>); 3] = [
    ("8 hours", Some(8 * HOUR)),
    ("1 week", Some(7 * 24 * HOUR)),
    ("Always", None),
];

// seconds, the only ones whatsapp offers
pub const TIMERS: [(&str, u32); 4] = [
    ("24 hours", 24 * 60 * 60),
    ("7 days", 7 * 24 * 60 * 60),
    ("90 days", 90 * 24 * 60 * 60),
    ("Off", 0),
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChatAction {
    ShowInfo,
    Search,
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
    AddFavorite,
    RemoveFavorite,
    ChooseTimer,
    // seconds, 0 for ever
    SetTimer(u32),
    Export,
    // of the newest message from someone else
    Report,
    Block,
    Unblock,
    Clear,
    Delete,
    LeaveGroup,
}

impl ChatAction {
    // what cannot be taken back, or changes what others can do
    pub fn asks_first(self) -> bool {
        use ChatAction::{Block, Clear, Delete, LeaveGroup, Report};

        matches!(self, Block | Clear | Delete | LeaveGroup | Report)
    }

    // below the line in a menu
    pub fn is_last(self) -> bool {
        self.asks_first() || self == ChatAction::Unblock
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
    actions.push(favorite_action(chat));
    actions.extend(last_actions(chat, is_blocked));

    actions
}

// the lower half of every menu and of the page about a chat
pub fn last_actions(chat: &Chat, is_blocked: Option<bool>) -> Vec<ChatAction> {
    let mut actions = Vec::new();

    actions.extend(block_action(is_blocked));

    // a deleted chat would come back with the next message of a group i am still in
    if chat.is_group() && !chat.has_left {
        actions.extend([ChatAction::LeaveGroup, ChatAction::Clear]);
    } else {
        actions.extend([ChatAction::Clear, ChatAction::Delete]);
    }

    actions
}

pub fn mute_action(chat: &Chat, now: i64) -> ChatAction {
    if chat.muted_until > now {
        ChatAction::Unmute
    } else {
        ChatAction::ChooseMuteTime
    }
}

pub fn favorite_action(chat: &Chat) -> ChatAction {
    if chat.is_favorite {
        ChatAction::RemoveFavorite
    } else {
        ChatAction::AddFavorite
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
    // what the menu above the open chat offers
    pub fn open_chat_actions(&self, id: &str, now: i64) -> Vec<ChatAction> {
        let is_blocked = self.is_blocked(id);
        let mut actions = vec![ChatAction::ShowInfo, ChatAction::Search];

        // someone from a group can have no chat yet
        let Some(chat) = self.chat(id) else {
            actions.push(ChatAction::Close);
            actions.extend(block_action(is_blocked));

            return actions;
        };

        actions.extend([ChatAction::Select, mute_action(chat, now)]);

        if self.can_set_timer() {
            actions.push(ChatAction::ChooseTimer);
        }

        actions.extend([favorite_action(chat), ChatAction::Export, ChatAction::Close]);

        if self.newest_from_others().is_some() {
            actions.push(ChatAction::Report);
        }

        actions.extend(last_actions(chat, is_blocked));

        actions
    }

    // some groups leave it to their admins
    fn can_set_timer(&self) -> bool {
        let Some(open) = self.open_chat.as_ref().filter(|_| self.can_write()) else {
            return false;
        };

        !open.is_group || open.group.as_ref().is_some_and(|group| group.i_can_edit)
    }

    fn newest_from_others(&self) -> Option<&str> {
        let messages = &self.open_chat.as_ref()?.messages;
        let is_theirs = |message: &&store::Message| !message.from_me && can_be_answered(message);

        messages.iter().rev().find(is_theirs).map(|message| message.id.as_str())
    }

    fn choose_timer(&mut self, id: String) {
        match self.store.timer(&id) {
            Ok(current) => self.layer = Some(Layer::Dialog(Dialog::Timer { id, current })),
            Err(error) => self.show_failure("Could not read the timer", error),
        }
    }

    // the question can belong to a chat that is not open any more
    fn report_chat(&mut self, chat: &str) -> Task<Message> {
        let is_open = self.open_chat.as_ref().is_some_and(|open| open.id == chat);
        let newest = self.newest_from_others().filter(|_| is_open).map(String::from);

        match newest {
            Some(message) => self.report(&message, ReportedFrom::Chat),
            None => Task::none(),
        }
    }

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

        self.do_to_chat(id, action, layer)
    }

    // the layer is what was open when it was clicked
    fn do_to_chat(&mut self, id: String, action: ChatAction, layer: Option<Layer>) -> Task<Message> {
        match action {
            ChatAction::ShowInfo => self.update_info(InfoMessage::Open(id)),
            ChatAction::Search => self.show_chat_search(),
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
            ChatAction::AddFavorite => self.change_chat(
                id,
                |change| change.set_favorite(true),
                "Could not add to Favorites",
            ),
            ChatAction::RemoveFavorite => self.change_chat(
                id,
                |change| change.set_favorite(false),
                "Could not remove from Favorites",
            ),
            ChatAction::ChooseTimer => {
                self.choose_timer(id);

                Task::none()
            }
            ChatAction::SetTimer(seconds) => self.change_chat(
                id,
                move |change| change.set_timer(seconds),
                "Could not change how long messages stay",
            ),
            ChatAction::Export => self.export_chat(id),
            ChatAction::Report => self.report_chat(&id),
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

    pub(super) fn mark_all_read(&mut self) -> Task<Message> {
        self.layer = None;

        let unread = self.chats.iter().filter(|chat| chat.is_unread());
        let ids = unread.map(|chat| chat.id.clone()).collect();

        self.change_chats(ids, ChatChange::mark_read, "Could not mark every chat as read")
    }

    // one after the other, whatsapp slows down a burst
    pub(super) fn change_chats<Change, Answer>(
        &mut self,
        ids: Vec<String>,
        change: Change,
        failure: &'static str,
    ) -> Task<Message>
    where
        Change: Fn(ChatChange) -> Answer + Send + 'static,
        Answer: Future<Output = Result<(), Problem>> + Send + 'static,
    {
        let mut chats = Vec::new();

        for id in ids {
            let Some(chat) = self.chat_change(id) else {
                return self.say_offline();
            };

            chats.push(chat);
        }

        let change_all = async move {
            for chat in chats {
                change(chat).await?;
            }

            Ok::<(), Problem>(())
        };

        Task::perform(change_all, move |result| message_menu::report(failure, result))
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
            ChatAction::Report,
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
    fn the_menu_above_the_chat_offers_what_works() {
        let mut app = app_with_open_chat();
        let actions = app.open_chat_actions(FRIEND, 0);
        assert!(actions.contains(&ChatAction::ChooseTimer));
        assert!(actions.contains(&ChatAction::Report));

        // the lower half is one block
        let first_last = actions.iter().position(|action| action.is_last()).unwrap();
        assert!(actions[first_last..].iter().all(|action| action.is_last()));

        let _ = app.update(Message::ActOnChat(FRIEND.into(), ChatAction::ChooseTimer));
        assert!(matches!(app.layer, Some(Layer::Dialog(Dialog::Timer { .. }))));

        let _ = app.update(Message::ActOnChat(FRIEND.into(), ChatAction::SetTimer(0)));
        assert!(app.layer.is_none());
        assert!(app.toast.is_some(), "there is no connection");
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
