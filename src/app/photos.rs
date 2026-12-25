use iced::futures::SinkExt;
use iced::futures::channel::mpsc::Sender;
use iced::{Task, stream, task};
use tokio::sync::Semaphore;

use super::{App, Message};
use crate::picture::{self, BubblePlace, ShownPhoto};
use crate::whatsapp::{MediaProblem, MediaRequest};

// a big photo needs a lot of memory for a moment
static DECODERS: Semaphore = Semaphore::const_new(2);

// a photo of the open chat that is on screen or close to it
#[derive(Debug)]
pub struct Photo {
    // the thumbnail until the photo is here, none when there is nothing to show yet
    pub picture: Option<ShownPhoto>,
    pub state: PhotoState,
}

#[derive(Debug)]
pub enum PhotoState {
    // dropping it ends the download
    Loading(#[allow(dead_code)] task::Handle),
    Ready,
    // in bytes. waits for a click
    TooBig(u64),
    Failed,
}

#[derive(Debug, Clone)]
pub enum PhotoMessage {
    Show,
    Hide,
    // a click after a failure, or on one that is too big to come by itself
    Load,
    Blurred(ShownPhoto),
    Loaded(Result<ShownPhoto, MediaProblem>),
}

impl App {
    // the id is that of a message in the open chat
    pub(super) fn update_photo(&mut self, id: String, message: PhotoMessage) -> Task<Message> {
        match message {
            PhotoMessage::Show if !self.photos.contains_key(&id) => self.load_photo(id, false),
            PhotoMessage::Show => Task::none(),
            PhotoMessage::Load => self.load_photo(id, true),
            PhotoMessage::Hide => {
                self.photos.remove(&id);

                Task::none()
            }
            PhotoMessage::Blurred(blurred) => {
                if let Some(photo) = self.photos.get_mut(&id) {
                    photo.picture = Some(blurred);
                }

                Task::none()
            }
            PhotoMessage::Loaded(result) => {
                self.finish_photo(&id, result);

                Task::none()
            }
        }
    }

    fn load_photo(&mut self, id: String, is_wanted: bool) -> Task<Message> {
        let Some(message) = self.message(&id) else {
            return Task::none();
        };

        let place = BubblePlace {
            size: message.media_size,
            scale: self.scale,
            // the time lies on the photo when there are no words below it
            is_shaded: message.text.is_empty(),
        };

        let Some(request) = self.media_request(&id, is_wanted) else {
            return Task::none();
        };

        let steps = stream::channel(1, async move |steps| load(request, place, steps).await);
        let key = id.clone();

        let (task, handle) = Task::stream(steps)
            .map(move |step| Message::Photo(id.clone(), step))
            .abortable();

        let photo = Photo {
            // a second try keeps what is already there
            picture: self.photos.remove(&key).and_then(|photo| photo.picture),
            state: PhotoState::Loading(handle.abort_on_drop()),
        };
        self.photos.insert(key, photo);

        task
    }

    fn finish_photo(&mut self, id: &str, result: Result<ShownPhoto, MediaProblem>) {
        // it was scrolled away or the chat was closed in the meantime
        let Some(photo) = self.photos.get_mut(id) else {
            return;
        };

        match result {
            Ok(picture) => {
                photo.picture = Some(picture);
                photo.state = PhotoState::Ready;
            }
            // goes on with the next connection
            Err(MediaProblem::Offline) => {}
            Err(MediaProblem::TooBig(size)) => photo.state = PhotoState::TooBig(size),
            Err(MediaProblem::Failed(reason)) => {
                log::warn!("failed to load a photo: {reason}");
                photo.state = PhotoState::Failed;
            }
        }
    }

    // none when no chat is open
    pub(super) fn media_request(&self, id: &str, is_wanted: bool) -> Option<MediaRequest> {
        let chat = self.open_chat.as_ref()?;

        Some(MediaRequest {
            client: self.client.clone().filter(|_| self.is_online()),
            store: self.store.clone(),
            chat: chat.id.clone(),
            id: String::from(id),
            is_wanted,
        })
    }

    // what did not arrive is asked for again as soon as it is on screen
    pub(super) fn restart_media(&mut self) {
        self.photos
            .retain(|_, photo| matches!(photo.state, PhotoState::Ready | PhotoState::TooBig(_)));
        self.restart_stickers();
    }
}

async fn load(request: MediaRequest, place: BubblePlace, mut steps: Sender<PhotoMessage>) {
    if let Some(blurred) = blur(&request, place).await {
        let _ = steps.send(PhotoMessage::Blurred(blurred)).await;
    }

    let result = decode(&request, place).await;

    let _ = steps.send(PhotoMessage::Loaded(result)).await;
}

async fn blur(request: &MediaRequest, place: BubblePlace) -> Option<ShownPhoto> {
    let thumbnail = request.thumbnail()?;
    let decode = move || picture::decode_thumbnail(&thumbnail, place);

    // without it the place stays grey
    tokio::task::spawn_blocking(decode).await.ok()?.ok()
}

async fn decode(request: &MediaRequest, place: BubblePlace) -> Result<ShownPhoto, MediaProblem> {
    let path = request.load_file().await?;

    let Ok(_permit) = DECODERS.acquire().await else {
        return Err(MediaProblem::Offline);
    };

    let decode = move || {
        let file = std::fs::read(path).map_err(|error| error.to_string())?;

        picture::decode_photo(&file, place)
    };

    let photo = tokio::task::spawn_blocking(decode)
        .await
        .map_err(|error| error.to_string())??;

    Ok(photo)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{Kind, Media, NewMessage, Store};
    use crate::whatsapp::Update;
    use std::path::Path;
    use std::sync::Arc;

    const FRIEND: &str = "1@s.whatsapp.net";

    fn app_with_photo() -> App {
        let store = Store::open(Path::new(":memory:")).expect("failed to open store");
        let photo = NewMessage {
            chat: FRIEND.into(),
            id: "photo".into(),
            sender: FRIEND.into(),
            kind: Kind::Photo,
            media: Some(Media {
                proto: Some(Vec::new()),
                width: Some(40),
                height: Some(30),
            }),
            ..NewMessage::default()
        };
        store.add_message(&photo).expect("failed to add");

        let mut app = App::new(Arc::new(store)).0;
        let _ = app.update(Message::OpenChat(FRIEND.into()));
        let _ = app.update(Message::Photo("photo".into(), PhotoMessage::Show));

        app
    }

    fn finish_with(app: &mut App, problem: MediaProblem) {
        let step = PhotoMessage::Loaded(Err(problem));
        let _ = app.update(Message::Photo("photo".into(), step));
    }

    #[test]
    fn a_photo_waits_for_the_connection_without_an_error() {
        let mut app = app_with_photo();

        finish_with(&mut app, MediaProblem::Offline);
        assert!(matches!(app.photos["photo"].state, PhotoState::Loading(_)));

        // the view asks for what is missing on the next frame
        let _ = app.update(Message::WhatsApp(Update::Connected));
        assert!(app.photos.is_empty());
    }

    #[test]
    fn a_failed_photo_stays_until_it_is_clicked_or_connected_again() {
        let mut app = app_with_photo();
        finish_with(&mut app, MediaProblem::Failed("broken".into()));

        let _ = app.update(Message::Photo("photo".into(), PhotoMessage::Show));
        assert!(matches!(app.photos["photo"].state, PhotoState::Failed));

        let _ = app.update(Message::Photo("photo".into(), PhotoMessage::Load));
        assert!(matches!(app.photos["photo"].state, PhotoState::Loading(_)));

        finish_with(&mut app, MediaProblem::Failed("broken".into()));
        let _ = app.update(Message::WhatsApp(Update::Connected));
        assert!(app.photos.is_empty());
    }

    #[tokio::test]
    async fn a_big_photo_is_not_loaded_without_a_click() {
        use whatsapp_rust::prelude::{ProtoMessage, wa};

        let store = Store::open(Path::new(":memory:")).expect("failed to open store");
        let mut proto = wa::message::ImageMessage::default();
        proto.file_length = Some(20_000_000);

        let photo = NewMessage {
            chat: FRIEND.into(),
            id: "big".into(),
            kind: Kind::Photo,
            media: Some(Media {
                proto: Some(proto.encode_to_vec()),
                width: None,
                height: None,
            }),
            ..NewMessage::default()
        };
        store.add_message(&photo).expect("failed to add");

        let mut request = MediaRequest {
            client: None,
            store: Arc::new(store),
            chat: FRIEND.into(),
            id: "big".into(),
            is_wanted: false,
        };
        let result = request.load_file().await;
        assert_eq!(result, Err(MediaProblem::TooBig(20_000_000)));

        // with a click only the connection is missing
        request.is_wanted = true;
        assert_eq!(request.load_file().await, Err(MediaProblem::Offline));
    }
}
