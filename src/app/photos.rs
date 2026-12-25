use std::path::PathBuf;

use iced::Task;
use iced::widget::image::Handle;
use tokio::sync::Semaphore;

use super::{App, Message};
use crate::picture;

/// a big photo needs a lot of memory for a moment
static DECODERS: Semaphore = Semaphore::const_new(2);

/// A photo of the open chat that is on screen or close to it.
#[derive(Debug, Clone)]
pub enum Photo {
    Loading,
    /// has the pixels it needs on screen and round corners, the renderer can do neither well
    Ready {
        handle: Handle,
        width: f32,
        height: f32,
    },
    Failed,
}

impl App {
    pub(super) fn show_photo(&mut self, id: String) -> Task<Message> {
        if self.photos.contains_key(&id) {
            return Task::none();
        }

        let messages = self.open_chat.iter().flat_map(|chat| &chat.messages);
        let Some(message) = messages.into_iter().find(|message| message.id == id) else {
            return Task::none();
        };

        let Some(path) = message.media_path.clone() else {
            return Task::none();
        };

        // the time lies on the photo when there are no words below it
        let shaded = message.text.is_empty();
        let load = load(path, message.media_size, self.scale, shaded);

        self.photos.insert(id.clone(), Photo::Loading);

        Task::perform(load, move |photo| Message::PhotoLoaded(id.clone(), photo))
    }

    pub(super) fn finish_photo(&mut self, id: String, photo: Photo) {
        // it was scrolled away or the chat was closed in the meantime
        if matches!(self.photos.get(&id), Some(Photo::Loading)) {
            self.photos.insert(id, photo);
        }
    }
}

async fn load(path: PathBuf, size: Option<(u32, u32)>, scale: f32, shaded: bool) -> Photo {
    let Ok(_permit) = DECODERS.acquire().await else {
        return Photo::Failed;
    };

    let decode = move || {
        let file = std::fs::read(path).map_err(|error| error.to_string())?;

        picture::decode_photo(&file, size, scale, shaded)
    };

    let result = tokio::task::spawn_blocking(decode)
        .await
        .unwrap_or_else(|error| Err(error.to_string()));

    match result {
        Ok((handle, (width, height))) => Photo::Ready {
            handle,
            width,
            height,
        },
        Err(error) => {
            log::warn!("failed to read a photo: {error}");

            Photo::Failed
        }
    }
}
