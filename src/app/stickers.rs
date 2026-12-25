use std::sync::{Arc, Mutex, PoisonError};

use iced::{Task, task};
use whatsapp_rust::prelude::{ProtoMessage, wa};

use super::{App, Message};
use crate::picture::{self, Frame, Player};
use crate::store::Kind;
use crate::whatsapp::{MediaProblem, MediaRequest};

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

#[derive(Debug, Clone)]
pub enum StickerMessage {
    Show,
    Hide,
    Retry,
    Loaded(Result<Sticker, MediaProblem>),
}

impl App {
    pub(super) fn update_sticker(&mut self, id: String, message: StickerMessage) -> Task<Message> {
        match message {
            StickerMessage::Show => return self.show_sticker(id),
            StickerMessage::Hide => self.hide_sticker(&id),
            StickerMessage::Retry => return self.load_sticker(id, None, true),
            StickerMessage::Loaded(result) => self.finish_sticker(id, result),
        }

        Task::none()
    }

    fn show_sticker(&mut self, id: String) -> Task<Message> {
        let still = match self.stickers.get(&id) {
            None => None,
            Some(Sticker::Paused(frame)) => Some(frame.clone()),
            Some(_) => return Task::none(),
        };

        self.load_sticker(id, still, false)
    }

    fn load_sticker(&mut self, id: String, still: Option<Frame>, is_wanted: bool) -> Task<Message> {
        let Some(request) = self.media_request(&id, is_wanted) else {
            return Task::none();
        };

        let key = id.clone();

        let (task, handle) = Task::perform(load(request), move |result| {
            Message::Sticker(id.clone(), StickerMessage::Loaded(result))
        })
        .abortable();

        let loading = Sticker::Loading(still, handle.abort_on_drop());
        self.stickers.insert(key, loading);

        task
    }

    /// Only visible stickers are decoded, the others keep the picture they stopped at.
    fn hide_sticker(&mut self, id: &str) {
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

    fn finish_sticker(&mut self, id: String, result: Result<Sticker, MediaProblem>) {
        // it was hidden or the chat was closed in the meantime
        if !matches!(self.stickers.get(&id), Some(Sticker::Loading(..))) {
            return;
        }

        let sticker = match result {
            Ok(sticker) => sticker,
            // goes on with the next connection
            Err(MediaProblem::Offline) => return,
            Err(problem) => {
                log::warn!("failed to load a sticker: {problem:?}");

                Sticker::Failed
            }
        };

        self.stickers.insert(id, sticker);
    }

    // what did not arrive is asked for again as soon as it is on screen
    pub(super) fn restart_stickers(&mut self) {
        let mut waiting = Vec::new();

        for (id, sticker) in &self.stickers {
            if matches!(sticker, Sticker::Loading(..)) {
                waiting.push(id.clone());
            }
        }

        for id in waiting {
            self.hide_sticker(&id);
        }

        self.stickers
            .retain(|_, sticker| !matches!(sticker, Sticker::Failed));
    }
}

fn still_of(player: &Mutex<Player>) -> Frame {
    let player = player.lock().unwrap_or_else(PoisonError::into_inner);

    player.frame.clone()
}

async fn load(request: MediaRequest) -> Result<Sticker, MediaProblem> {
    let source = request.source()?;

    if source.kind == Kind::LottieSticker {
        let proto = source
            .proto
            .ok_or_else(|| String::from("the sticker has no data"))?;

        let sticker = tokio::task::spawn_blocking(move || read_lottie(&proto))
            .await
            .map_err(|error| error.to_string())??;

        return Ok(sticker);
    }

    let path = request.load_file().await?;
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
