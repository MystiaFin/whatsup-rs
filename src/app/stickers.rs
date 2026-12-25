use std::sync::{Arc, Mutex, PoisonError};

use iced::{Task, task};
use whatsapp_rust::Client;
use whatsapp_rust::prelude::{ProtoMessage, wa};

use super::{App, Message};
use crate::picture::{self, Frame, Player};
use crate::store::{Kind, Store};
use crate::whatsapp;

const LONGEST_EMOJI: usize = 8;

#[derive(Debug, Clone)]
pub enum Sticker {
    /// the still picture stays visible until the decoder has started again.
    /// dropping the handle ends a decoder that is still at the first frame
    Loading(Option<Frame>, #[allow(dead_code)] task::Handle),
    /// only the thread that draws uses it, the lock is for iced's messages
    Playing(Arc<Mutex<Player>>),
    /// scrolled away, nothing is decoded
    Paused(Frame),
    /// a vector animation, there is only a small picture or an emoji to show
    Lottie {
        picture: Option<Frame>,
        emoji: Option<String>,
    },
    Failed,
}

impl App {
    pub(super) fn show_sticker(&mut self, id: String) -> Task<Message> {
        let still = match self.stickers.get(&id) {
            None => None,
            Some(Sticker::Paused(frame)) => Some(frame.clone()),
            Some(_) => return Task::none(),
        };

        let Some(chat) = &self.open_chat else {
            return Task::none();
        };

        let load = load(
            self.client.clone(),
            self.store.clone(),
            chat.id.clone(),
            id.clone(),
        );
        let key = id.clone();

        let (task, handle) = Task::perform(load, move |result| {
            let sticker = result.unwrap_or_else(|error| {
                log::warn!("failed to load a sticker: {error}");

                Sticker::Failed
            });

            Message::StickerLoaded(id.clone(), sticker)
        })
        .abortable();

        let loading = Sticker::Loading(still, handle.abort_on_drop());
        self.stickers.insert(key, loading);

        task
    }

    pub(super) fn retry_sticker(&mut self, id: String) -> Task<Message> {
        self.stickers.remove(&id);

        self.show_sticker(id)
    }

    /// Only visible stickers are decoded, the others keep the picture they stopped at.
    pub(super) fn hide_sticker(&mut self, id: &str) {
        let still = match self.stickers.get(id) {
            Some(Sticker::Playing(player)) => Some(still_of(player)),
            Some(Sticker::Loading(still, _)) => still.clone(),
            _ => return,
        };

        match still {
            Some(frame) => self.stickers.insert(id.to_string(), Sticker::Paused(frame)),
            None => self.stickers.remove(id),
        };
    }

    pub(super) fn finish_sticker(&mut self, id: String, sticker: Sticker) {
        // it was hidden or the chat was closed in the meantime
        if !matches!(self.stickers.get(&id), Some(Sticker::Loading(..))) {
            return;
        }

        self.stickers.insert(id, sticker);
    }
}

fn still_of(player: &Mutex<Player>) -> Frame {
    let player = player.lock().unwrap_or_else(PoisonError::into_inner);

    player.frame.clone()
}

async fn load(
    client: Option<Arc<Client>>,
    store: Arc<Store>,
    chat: String,
    id: String,
) -> Result<Sticker, String> {
    let source = store
        .media_source(&chat, &id)
        .map_err(|error| error.to_string())?;

    if source.kind == Kind::LottieSticker {
        let proto = source.proto.ok_or("the sticker has no data")?;

        return tokio::task::spawn_blocking(move || read_lottie(&proto))
            .await
            .map_err(|error| error.to_string())?;
    }

    let path = match source.path.filter(|path| path.exists()) {
        Some(path) => path,
        None => {
            let client = client.ok_or("not connected")?;

            whatsapp::download_media(client, store, chat, id).await?
        }
    };

    let file = tokio::fs::read(path)
        .await
        .map_err(|error| error.to_string())?;
    let player = Player::open(file).await?;

    Ok(Sticker::Playing(Arc::new(Mutex::new(player))))
}

fn read_lottie(proto: &[u8]) -> Result<Sticker, String> {
    let sticker =
        wa::message::StickerMessage::decode_from_slice(proto).map_err(|error| error.to_string())?;

    let picture = sticker
        .png_thumbnail
        .and_then(|bytes| picture::decode_first(bytes).ok());

    // the text comes from the sender, so it is cut short
    let emoji = sticker
        .emojis
        .map(|emojis| emojis.trim().chars().take(LONGEST_EMOJI).collect::<String>())
        .filter(|emojis| !emojis.is_empty());

    Ok(Sticker::Lottie { picture, emoji })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lottie_sticker_falls_back_to_its_emoji() {
        let mut sticker = wa::message::StickerMessage::default();
        sticker.emojis = Some("🎉".into());
        sticker.png_thumbnail = Some(b"broken".to_vec());

        let Ok(Sticker::Lottie { picture, emoji }) = read_lottie(&sticker.encode_to_vec()) else {
            panic!("expected a placeholder");
        };

        assert!(picture.is_none());
        assert_eq!(emoji.as_deref(), Some("🎉"));
    }
}
