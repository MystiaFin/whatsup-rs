use std::collections::HashMap;

use iced::Task;
use iced::widget::{operation, scrollable};

use super::{SidePage, place, App, MESSAGE_LIST, Message, OlderMessages, Selection};
use crate::store::{self, PinnedMessage};
use crate::whatsapp::{self, Group};

pub(super) const PAGE_SIZE: u32 = 100;
// this close to the end the newest message is on screen
const NEAR_END: f32 = 20.0;
// this close to an end of what is loaded the next messages are loaded
const NEAR_LOADED: f32 = 800.0;

#[derive(Debug, Clone)]
pub enum ChatMessage {
    Open(String),
    LoadOlder,
    ShowNewest,
    Scrolled(ScrollPlace),
    // how far the message list is from its end now
    Jumped(f32),
    ShowPinned,
}

// how far the message list is from both ends, in logical pixels
#[derive(Debug, Clone, Copy)]
pub struct ScrollPlace {
    pub from_start: f32,
    pub from_end: f32,
}

pub struct OpenChat {
    pub id: String,
    pub name: String,
    pub is_group: bool,
    pub messages: Vec<store::Message>,
    pub has_older: bool,
    pub(super) limit: u32,
    // row of the last message shown, None shows everything up to the newest
    pub until: Option<i64>,
    // false while the newest message is out of sight, then nothing counts as read
    pub sees_newest: bool,
    // newest pin first
    pub pinned: Vec<PinnedMessage>,
    // counts the clicks on the bar of pinned messages
    pub shown_pin: usize,
    // none when no marks can be set
    pub selection: Option<Selection>,
    // none for one person, and until the server answered
    pub group: Option<Group>,
    // the message the list is about to move to, until then its position means nothing
    pub jump_target: Option<String>,
    // the message under the pointer
    pub hovered: Option<String>,
    // how often "Read more" was clicked, by message
    pub unfolded: HashMap<String, usize>,
}

impl OpenChat {
    fn sees_newest_at(&self, from_end: f32) -> bool {
        self.until.is_none() && from_end < NEAR_END
    }

    // some newer ones are stored but not in the list
    fn is_near_newer(&self, place: ScrollPlace) -> bool {
        self.until.is_some() && place.from_end < NEAR_LOADED
    }
}

impl App {
    // as whatsapp knows me, the number until then
    pub fn own_name(&self) -> String {
        let name = self.client.as_ref().map(|client| client.push_name());

        if let Some(name) = name.filter(|name| !name.is_empty()) {
            return name;
        }

        let id = self.own_id.as_deref().unwrap_or_default();

        self.store.display_name(id).unwrap_or_default()
    }

    // tells the chat with myself from the others
    pub fn shown_name(&self, id: &str, name: &str) -> String {
        if self.own_id.as_deref() == Some(id) {
            format!("{name} (You)")
        } else {
            String::from(name)
        }
    }

    // not in a group i have left
    pub fn can_write(&self) -> bool {
        let Some(open) = &self.open_chat else {
            return false;
        };

        !self.chat(&open.id).is_some_and(|chat| chat.is_group() && chat.has_left)
    }

    pub(super) fn update_chat(&mut self, message: ChatMessage) -> Task<Message> {
        match message {
            ChatMessage::Open(id) => self.open(id),
            ChatMessage::LoadOlder => self.load_older(),
            ChatMessage::ShowNewest => self.show_newest(),
            ChatMessage::Scrolled(place) => self.notice_scroll(place),
            ChatMessage::Jumped(from_end) => self.finish_jump(from_end),
            ChatMessage::ShowPinned => self.show_pinned(),
        }
    }

    pub(super) fn open(&mut self, id: String) -> Task<Message> {
        if !self.switch_chat(&id) {
            return self.focus_typing_place();
        }

        place::remember_chat(&id);

        Task::batch([
            self.show_newest(),
            self.load_open_group(),
            self.focus_typing_place(),
        ])
    }

    pub(super) fn show_newest(&mut self) -> Task<Message> {
        let Some(chat) = &mut self.open_chat else {
            return Task::none();
        };

        // older messages are only worth keeping when nothing is missing after them
        if chat.until.take().is_some() {
            chat.limit = PAGE_SIZE;
        }

        chat.sees_newest = true;
        chat.jump_target = None;
        self.reload();

        // the list is anchored to the bottom, so its start is the newest message
        let scroll_down = operation::snap_to(MESSAGE_LIST, scrollable::RelativeOffset::START);

        Task::batch([scroll_down, self.mark_open_chat_read()])
    }

    // the view asks before it reports a move, most of them change nothing
    pub fn reacts_to(&self, place: ScrollPlace) -> bool {
        let Some(chat) = &self.open_chat else {
            return false;
        };

        if chat.jump_target.is_some() {
            return false;
        }

        chat.sees_newest_at(place.from_end) != chat.sees_newest
            || self.is_near_older(chat, place)
            || chat.is_near_newer(place)
    }

    fn notice_scroll(&mut self, place: ScrollPlace) -> Task<Message> {
        let is_jumping = |chat: &OpenChat| chat.jump_target.is_some();

        if self.open_chat.as_ref().is_none_or(is_jumping) {
            return Task::none();
        }

        Task::batch([self.notice_newest(place.from_end), self.load_near(place)])
    }

    // what comes next is there before the end of the list is reached
    fn load_near(&mut self, place: ScrollPlace) -> Task<Message> {
        let Some(chat) = &self.open_chat else {
            return Task::none();
        };

        if chat.is_near_newer(place) {
            return self.load_newer(place.from_end);
        }

        if self.is_near_older(chat, place) {
            return self.load_older();
        }

        Task::none()
    }

    fn is_near_older(&self, chat: &OpenChat, place: ScrollPlace) -> bool {
        let can_load = matches!(
            self.older_messages(chat),
            OlderMessages::Stored | OlderMessages::OnPhone
        );

        can_load && place.from_start < NEAR_LOADED
    }

    pub(super) fn notice_newest(&mut self, from_end: f32) -> Task<Message> {
        let Some(chat) = &mut self.open_chat else {
            return Task::none();
        };

        let saw_newest = chat.sees_newest;
        chat.sees_newest = chat.sees_newest_at(from_end);

        if saw_newest || !chat.sees_newest {
            return Task::none();
        }

        self.mark_open_chat_read()
    }

    // Returns false when nothing changed. The messages are there after a reload.
    pub(super) fn switch_chat(&mut self, id: &str) -> bool {
        // the stickers on screen would not ask for their pictures a second time
        if self.open_chat.as_ref().is_some_and(|open| open.id == id) {
            return false;
        }

        // the name follows with the messages, someone from a group can have no chat yet
        self.open_chat = Some(OpenChat {
            id: String::from(id),
            name: String::new(),
            is_group: id.ends_with("@g.us"),
            messages: Vec::new(),
            has_older: false,
            limit: PAGE_SIZE,
            until: None,
            sees_newest: true,
            pinned: Vec::new(),
            shown_pin: 0,
            selection: None,
            group: None,
            jump_target: None,
            unfolded: HashMap::new(),
            hovered: None,
        });
        // the calls take the place of the chat too
        self.side.take_if(|side| matches!(side, SidePage::Calls(_)));
        self.layer = None;
        self.viewer = None;
        self.stickers.clear();
        self.photos.clear();
        self.quote_pictures.clear();
        self.panel = None;
        self.found = None;
        self.drafts.entry(id.to_string()).or_default();

        true
    }

    pub(super) fn close_chat(&mut self) {
        self.open_chat = None;
        self.panel = None;
        self.stickers.clear();
        self.photos.clear();
        self.quote_pictures.clear();
    }

    pub(super) fn mark_open_chat_read(&self) -> Task<Message> {
        let Some(chat) = &self.open_chat else {
            return Task::none();
        };

        let Some(client) = &self.client else {
            return Task::none();
        };

        let has_unread = self
            .chats
            .iter()
            .any(|entry| entry.id == chat.id && entry.is_unread());

        if !has_unread || !chat.sees_newest || !self.is_looked_at() || !self.is_online() {
            return Task::none();
        }

        let mark = whatsapp::mark_read(client.clone(), self.store.clone(), chat.id.clone());

        Task::perform(mark, |()| Message::Finished(Ok(())))
    }

    pub(super) fn reload_open_chat(&mut self) -> rusqlite::Result<()> {
        let Some(open) = &mut self.open_chat else {
            return Ok(());
        };

        // the chat moves to a new id once its phone number is known
        let current_id = self.store.resolve(&open.id)?;

        if current_id != open.id {
            if let Some(draft) = self.drafts.remove(&open.id) {
                self.drafts.insert(current_id.clone(), draft);
            }

            if let Some(voice) = self.new_voice.as_mut().filter(|voice| voice.chat == open.id) {
                voice.chat = current_id.clone();
            }

            open.id = current_id;
        }

        open.name = self.store.chat_name(&open.id)?;
        open.messages = self.store.messages(&open.id, open.limit, open.until)?;
        open.has_older = open.messages.len() == open.limit as usize;

        open.pinned = self.store.pinned_messages(&open.id)?;

        // nothing on screen can stop a sticker whose message is no longer in the list
        let messages = &open.messages;
        self.stickers
            .retain(|id, _| messages.iter().any(|message| message.id == *id));
        self.photos
            .retain(|id, _| messages.iter().any(|message| message.id == *id));

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::layers::tests::app_with_open_chat;
    use crate::store::{NewMessage, Status};

    #[test]
    fn nothing_is_written_to_a_group_i_left() {
        let mut app = app_with_open_chat();
        assert!(app.can_write());

        app.store
            .add_message(&NewMessage {
                chat: "5@g.us".into(),
                id: "left".into(),
                sender: "1@s.whatsapp.net".into(),
                text: "halo".into(),
                status: Status::Sent,
                ..NewMessage::default()
            })
            .expect("failed to add");
        let _ = app.update(Message::Chat(ChatMessage::Open("5@g.us".into())));
        assert!(app.can_write());

        app.store.set_left("5@g.us", true).expect("failed to leave");
        app.reload();
        assert!(!app.can_write());
    }
}
