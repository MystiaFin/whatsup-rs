use iced::{Size, Task};

use super::super::photos::decode_apart;
use super::super::viewer::read_file;
use super::super::{App, Message, Panel, ViewerMessage};
use super::InfoMessage;
use crate::picture;
use crate::store::{self, Collection, Kind, Store};

pub const TILE: Size = Size::new(78.0, 70.0);

const TILE_RADIUS: f32 = 6.0;
const MESSAGES_AT_ONCE: u32 = 100;

// everything of one kind that was sent in the chat
pub struct SharedPage {
    pub tab: Collection,
    // the newest first
    pub messages: Vec<store::Message>,
    limit: u32,
}

impl SharedPage {
    pub fn new(tab: Collection) -> Self {
        Self {
            tab,
            messages: Vec::new(),
            limit: MESSAGES_AT_ONCE,
        }
    }

    pub fn has_more(&self) -> bool {
        self.messages.len() == self.limit as usize
    }

    pub(super) fn show_more(&mut self) {
        self.limit += MESSAGES_AT_ONCE;
    }

    pub(super) fn reload(&mut self, store: &Store, chat: &str) -> rusqlite::Result<()> {
        self.messages = store.collect(chat, self.tab, self.limit)?;

        Ok(())
    }
}

impl App {
    pub(super) fn load_tile(&mut self, id: String) -> Task<Message> {
        let Some(Panel::Info(info)) = &mut self.panel else {
            return Task::none();
        };

        if info.tiles.contains_key(&id) {
            return Task::none();
        }

        info.tiles.insert(id.clone(), None);
        let chat = info.id.clone();

        let request = self.media_request_in(chat, &id, false);
        let scale = self.appearance.scale;
        let decode = decode_apart(move |_stop| {
            let file = read_file(&request).or_else(|| request.thumbnail());
            let file = file.ok_or("there is no small picture")?;
            let pixels = |length: f32| (length * scale).round() as u32;

            picture::decode_tile(&file, pixels(TILE.width), pixels(TILE.height), TILE_RADIUS * scale)
        });

        Task::perform(decode, move |tile| {
            Message::Info(InfoMessage::TileLoaded(id.clone(), tile.ok()))
        })
    }

    // the page can be about someone whose chat is not the open one
    pub(super) fn open_shared(&mut self, id: String) -> Task<Message> {
        let Some(Panel::Info(info)) = &self.panel else {
            return Task::none();
        };

        let chat = info.id.clone();

        if self.open_chat.as_ref().is_none_or(|open| open.id != chat) {
            return self.open_hit(chat, id);
        }

        let kind = self.store.message(&chat, &id).ok().flatten().map(|message| message.kind);

        match kind {
            Some(Kind::Document) => self.open_file(&id),
            Some(_) => self.update_viewer(ViewerMessage::Open(id)),
            None => Task::none(),
        }
    }
}
