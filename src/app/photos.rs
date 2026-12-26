use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use iced::futures::SinkExt;
use iced::futures::channel::mpsc::Sender;
use iced::{Task, stream, task};
use tokio::sync::Semaphore;

use super::{App, Message};
use crate::picture::{self, PhotoPlace, Player, ShownPhoto};
use crate::store::Kind;
use crate::whatsapp::{MediaProblem, MediaRequest};

// a big photo needs a lot of memory for a moment
static DECODERS: Semaphore = Semaphore::const_new(2);

// a photo of the open chat that is on screen or close to it
#[derive(Debug)]
pub struct Photo {
    // the thumbnail until the photo is here, none when there is nothing to show yet
    pub picture: Option<ShownPhoto>,
    pub state: PhotoState,
    // only a gif moves, and only while it is on screen
    pub motion: Option<Arc<Mutex<Player>>>,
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
    // stands in for the photo, or the first picture of a video
    Preview(ShownPhoto),
    // a gif, ready to play
    Moving(Arc<Mutex<Player>>),
    // a file without a picture of its own is here
    Arrived(Result<(), MediaProblem>),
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
            step => {
                // it was scrolled away or the chat was closed in the meantime
                if let Some(photo) = self.photos.get_mut(&id) {
                    photo.follow(step);
                }

                Task::none()
            }
        }
    }

    fn load_photo(&mut self, id: String, is_wanted: bool) -> Task<Message> {
        let Some(message) = self.message(&id) else {
            return Task::none();
        };

        let place = PhotoPlace::Bubble {
            size: message.media_size,
            scale: self.appearance.scale,
            // the time lies on the photo when there are no words below it
            is_shaded: message.text.is_empty() && message.kind != Kind::VideoNote,
            is_round: message.kind == Kind::VideoNote,
        };

        let Some(request) = self.media_request(&id, is_wanted) else {
            return Task::none();
        };

        let kind = message.kind;
        let old = self.photos.remove(&id);
        let (task, photo) = if matches!(kind, Kind::Photo | Kind::Text) {
            start_load(request, place, old)
        } else {
            let moving_kind = Some(kind).filter(|kind| kind.is_video());

            start_fetch(request, place, moving_kind, old)
        };
        self.photos.insert(id.clone(), photo);

        task.map(move |step| Message::Photo(id.clone(), step))
    }

    // none when no chat is open
    pub(super) fn media_request(&self, id: &str, is_wanted: bool) -> Option<MediaRequest> {
        let chat = self.open_chat.as_ref()?;

        Some(self.media_request_in(chat.id.clone(), id, is_wanted))
    }

    pub(super) fn media_request_in(&self, chat: String, id: &str, is_wanted: bool) -> MediaRequest {
        MediaRequest {
            client: self.online_client(),
            store: self.store.clone(),
            chat,
            id: String::from(id),
            is_wanted,
        }
    }

    // what did not arrive is asked for again as soon as it is on screen
    pub(super) fn restart_media(&mut self) -> Task<Message> {
        self.photos
            .retain(|_, photo| matches!(photo.state, PhotoState::Ready | PhotoState::TooBig(_)));
        self.restart_stickers();

        if let Some(viewer) = &mut self.viewer {
            viewer.forget_unfinished();
        }

        self.load_viewed()
    }
}

impl Photo {
    // what a load tells on its way
    pub(super) fn follow(&mut self, step: PhotoMessage) {
        match step {
            PhotoMessage::Preview(blurred) => self.picture = Some(blurred),
            PhotoMessage::Loaded(Ok(picture)) => {
                self.picture = Some(picture);
                self.state = PhotoState::Ready;
            }
            PhotoMessage::Loaded(Err(problem)) | PhotoMessage::Arrived(Err(problem)) => {
                self.stop(problem);
            }
            PhotoMessage::Moving(player) => self.motion = Some(player),
            PhotoMessage::Arrived(Ok(())) => self.state = PhotoState::Ready,
            PhotoMessage::Show | PhotoMessage::Hide | PhotoMessage::Load => {}
        }
    }

    fn stop(&mut self, problem: MediaProblem) {
        match problem {
            // goes on with the next connection
            MediaProblem::Offline => {}
            MediaProblem::TooBig(size) => self.state = PhotoState::TooBig(size),
            MediaProblem::Failed(reason) => {
                log::warn!("failed to load a file: {reason}");
                self.state = PhotoState::Failed;
            }
        }
    }
}

// a second try keeps what is already there
pub(super) fn start_load(
    request: MediaRequest,
    place: PhotoPlace,
    old: Option<Photo>,
) -> (Task<PhotoMessage>, Photo) {
    let steps = stream::channel(1, async move |steps| load(request, place, steps).await);

    follow_load(Task::stream(steps), old)
}

// for a video, a sound or a document, only a video has something to show
pub(super) fn start_fetch(
    request: MediaRequest,
    place: PhotoPlace,
    // none for a sound or a document
    moving_kind: Option<Kind>,
    old: Option<Photo>,
) -> (Task<PhotoMessage>, Photo) {
    let steps = stream::channel(1, async move |mut steps: Sender<PhotoMessage>| {
        if let Some(blurred) = blur(&request, place).await {
            let _ = steps.send(PhotoMessage::Preview(blurred)).await;
        }

        let result = request.load_file().await;

        if let (Ok(path), Some(kind)) = (&result, moving_kind) {
            show_video(path, kind, place, &mut steps).await;
        }

        let result = result.map(|_path| ());
        let _ = steps.send(PhotoMessage::Arrived(result)).await;
    });

    follow_load(Task::stream(steps), old)
}

// a codec that is not known keeps the blurred picture, it can still be opened
async fn show_video(
    path: &Path,
    kind: Kind,
    place: PhotoPlace,
    steps: &mut Sender<PhotoMessage>,
) {
    let file = path.to_path_buf();
    let decode = move |stop: &AtomicBool| picture::first_picture(file, place, stop);

    match decode_apart(decode).await {
        Ok(still) => {
            let _ = steps.send(PhotoMessage::Preview(still)).await;
        }
        Err(problem) => {
            log::info!("a video has no still picture: {problem:?}");

            return;
        }
    }

    if kind != Kind::Gif {
        return;
    }

    match picture::play_gif(path.to_path_buf(), place).await {
        Ok(player) => {
            let player = Arc::new(Mutex::new(player));
            let _ = steps.send(PhotoMessage::Moving(player)).await;
        }
        Err(error) => log::info!("a gif does not play: {error}"),
    }
}

// a decoder has its own thread, which does not end with the task that waits for it
struct StopOnDrop(Arc<AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

// not too many at once, and a damaged file cannot take anything else down. the flag is
// set when nobody waits for the picture any more
pub(super) async fn decode_apart<Decoded: Send + 'static>(
    decode: impl FnOnce(&AtomicBool) -> Result<Decoded, String> + Send + 'static,
) -> Result<Decoded, MediaProblem> {
    let Ok(permit) = DECODERS.acquire().await else {
        return Err(MediaProblem::Offline);
    };

    let stop = StopOnDrop(Arc::new(AtomicBool::new(false)));
    let inside = stop.0.clone();

    let run = move || {
        // it counts until the decoder has really ended
        let _permit = permit;

        decode(&inside)
    };

    let decoded = tokio::task::spawn_blocking(run)
        .await
        .map_err(|error| error.to_string())??;

    Ok(decoded)
}

fn follow_load(steps: Task<PhotoMessage>, old: Option<Photo>) -> (Task<PhotoMessage>, Photo) {
    let (task, handle) = steps.abortable();

    let photo = Photo {
        picture: old.and_then(|photo| photo.picture),
        state: PhotoState::Loading(handle.abort_on_drop()),
        motion: None,
    };

    (task, photo)
}

async fn load(request: MediaRequest, place: PhotoPlace, mut steps: Sender<PhotoMessage>) {
    if let Some(blurred) = blur(&request, place).await {
        let _ = steps.send(PhotoMessage::Preview(blurred)).await;
    }

    let result = decode(&request, place).await;

    let _ = steps.send(PhotoMessage::Loaded(result)).await;
}

async fn blur(request: &MediaRequest, place: PhotoPlace) -> Option<ShownPhoto> {
    let thumbnail = request.thumbnail()?;
    let decode = move || picture::decode_thumbnail(&thumbnail, place);

    // without it the place stays grey
    tokio::task::spawn_blocking(decode).await.ok()?.ok()
}

async fn decode(request: &MediaRequest, place: PhotoPlace) -> Result<ShownPhoto, MediaProblem> {
    if let Some(file) = request.inside() {
        return decode_apart(move |_: &AtomicBool| picture::decode_photo(&file, place)).await;
    }

    let path = request.load_file().await?;

    let decode = move |_: &AtomicBool| {
        let file = std::fs::read(path).map_err(|error| error.to_string())?;

        picture::decode_photo(&file, place)
    };

    decode_apart(decode).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::ChatMessage;
    use crate::store::{Media, NewMessage, Store};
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
                ..Media::default()
            }),
            ..NewMessage::default()
        };
        store.add_message(&photo).expect("failed to add");

        let mut app = App::new(Arc::new(store)).0;
        let _ = app.update(Message::Chat(ChatMessage::Open(FRIEND.into())));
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
    async fn a_decoder_ends_when_nobody_waits_for_it() {
        let (started, start) = tokio::sync::oneshot::channel();
        let (ended, end) = tokio::sync::oneshot::channel();

        let decode = move |stop: &AtomicBool| {
            let _ = started.send(());

            while !stop.load(Ordering::Relaxed) {
                std::thread::yield_now();
            }

            let _ = ended.send(());

            Ok(())
        };

        let waiting = tokio::spawn(decode_apart(decode));
        start.await.expect("it did not start");
        waiting.abort();
        end.await.expect("it did not end");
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
                ..Media::default()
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
