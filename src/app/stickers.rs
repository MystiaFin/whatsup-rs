use std::path::Path;
use std::sync::Arc;

use iced::Task;
use tokio::sync::Semaphore;
use whatsapp_rust::Client;
use whatsapp_rust::prelude::{ProtoMessage, wa};

use super::{App, Message};
use crate::picture::{self, Frame};
use crate::store::{Kind, Store};
use crate::whatsapp;

const LONGEST_EMOJI: usize = 8;

/// decoding uses a full core and a lot of memory
static DECODERS: Semaphore = Semaphore::const_new(2);

#[derive(Debug, Clone)]
pub enum Sticker {
    /// the still picture stays visible while the rest is decoded again
    Loading(Option<Frame>),
    Ready(Vec<Frame>),
    /// scrolled away, only the first frame is kept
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

        self.stickers.insert(id.clone(), Sticker::Loading(still));

        let load = load(
            self.client.clone(),
            self.store.clone(),
            chat.id.clone(),
            id.clone(),
        );

        Task::perform(load, move |result| {
            let sticker = result.unwrap_or_else(|error| {
                log::warn!("failed to load a sticker: {error}");

                Sticker::Failed
            });

            Message::StickerLoaded(id.clone(), sticker)
        })
    }

    pub(super) fn retry_sticker(&mut self, id: String) -> Task<Message> {
        self.stickers.remove(&id);

        self.show_sticker(id)
    }

    /// A long animation takes up to 33 MB, so only visible ones stay complete.
    pub(super) fn hide_sticker(&mut self, id: &str) {
        let first = match self.stickers.get(id) {
            Some(Sticker::Ready(frames)) if frames.len() > 1 => frames.first(),
            Some(Sticker::Loading(still)) => still.as_ref(),
            _ => return,
        };

        match first.cloned() {
            Some(frame) => self.stickers.insert(id.to_string(), Sticker::Paused(frame)),
            None => self.stickers.remove(id),
        };
    }

    pub(super) fn finish_sticker(&mut self, id: String, sticker: Sticker) {
        // it was hidden or the chat was closed in the meantime
        if !matches!(self.stickers.get(&id), Some(Sticker::Loading(_))) {
            return;
        }

        self.stickers.insert(id, sticker);
    }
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

        return run_decoder(move || read_lottie(&proto)).await;
    }

    let path = match source.path.filter(|path| path.exists()) {
        Some(path) => path,
        None => {
            let client = client.ok_or("not connected")?;

            whatsapp::download_media(client, store, chat, id).await?
        }
    };

    run_decoder(move || read_frames(&path)).await
}

async fn run_decoder(
    decode: impl FnOnce() -> Result<Sticker, String> + Send + 'static,
) -> Result<Sticker, String> {
    let _permit = DECODERS.acquire().await.map_err(|error| error.to_string())?;

    tokio::task::spawn_blocking(decode)
        .await
        .map_err(|error| error.to_string())?
}

fn read_frames(path: &Path) -> Result<Sticker, String> {
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;

    picture::decode_sticker(&bytes).map(Sticker::Ready)
}

fn read_lottie(proto: &[u8]) -> Result<Sticker, String> {
    let sticker =
        wa::message::StickerMessage::decode_from_slice(proto).map_err(|error| error.to_string())?;

    let picture = sticker
        .png_thumbnail
        .and_then(|bytes| picture::decode_sticker(&bytes).ok())
        .and_then(|frames| frames.into_iter().next());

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
        sticker.png_thumbnail = Some(b"broken".to_vec().into());

        let Ok(Sticker::Lottie { picture, emoji }) = read_lottie(&sticker.encode_to_vec()) else {
            panic!("expected a placeholder");
        };

        assert!(picture.is_none());
        assert_eq!(emoji.as_deref(), Some("🎉"));
    }
}
