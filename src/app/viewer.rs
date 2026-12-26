mod film;
mod zoom;

#[cfg(test)]
pub use film::ReadyFilm;
pub use film::{FilmMessage, OpenFilm};
pub use zoom::Zoom;

use std::collections::{HashMap, HashSet};

use iced::Task;
use iced::widget::image::Handle;

use super::photos::{start_fetch, start_load};
use super::{App, Message, Photo, PhotoMessage, PhotoState};
use crate::picture::{self, PhotoPlace};
use crate::store::{self, Kind, Viewable};
use crate::whatsapp::MediaRequest;

// to each side of the open photo
pub const MOST_THUMBNAILS: usize = 10;
pub const THUMBNAIL_SIDE: f32 = 68.0;

// shows the photos and videos of the open chat over the whole window
pub struct Viewer {
    // all photos and videos in the chat, the oldest first
    all: Vec<Viewable>,
    // which of them is open
    pub place: usize,
    // the open one, it can be older than the messages that are loaded
    pub message: store::Message,
    // the open one and its neighbours by message id, no others are kept in memory
    photos: HashMap<String, Photo>,
    // by message id, none when a message came without one
    thumbnails: HashMap<String, Option<Handle>>,
    pub zoom: Zoom,
    // none for a photo, and until the file of a video is here
    pub film: Option<OpenFilm>,
}

#[derive(Debug, Clone)]
pub enum ViewerMessage {
    // id of a message
    Open(String),
    Next,
    Previous,
    Close,
    // leaves the viewer for the place in the chat
    ShowInChat,
    Zoom(Zoom),
    Film(FilmMessage),
    Photo(String, PhotoMessage),
    ThumbnailsLoaded(Vec<(String, Option<Handle>)>),
}

impl Viewer {
    pub fn photo(&self) -> Option<&Photo> {
        self.photos.get(&self.message.id)
    }

    pub fn has_next(&self) -> bool {
        self.place + 1 < self.all.len()
    }

    pub fn has_previous(&self) -> bool {
        self.place > 0
    }

    // the strip below, as many to each side as there is room for
    pub fn strip(&self, to_each_side: usize) -> impl Iterator<Item = (&Viewable, Option<&Handle>)> {
        let start = self.place.saturating_sub(to_each_side);
        let end = usize::min(self.place + to_each_side + 1, self.all.len());

        self.all[start..end].iter().map(|viewable| {
            let thumbnail = self.thumbnails.get(&viewable.id).and_then(Option::as_ref);

            (viewable, thumbnail)
        })
    }

    // they are asked for once more
    pub(super) fn forget_unfinished(&mut self) {
        self.photos
            .retain(|_, photo| matches!(photo.state, PhotoState::Ready));
    }

    fn neighbours(&self) -> HashSet<String> {
        let start = self.place.saturating_sub(1);
        let end = usize::min(self.place + 2, self.all.len());

        self.all[start..end].iter().map(|viewable| viewable.id.clone()).collect()
    }
}

impl App {
    pub(super) fn update_viewer(&mut self, message: ViewerMessage) -> Task<Message> {
        match message {
            ViewerMessage::Open(id) => self.open_viewer(&id),
            ViewerMessage::Next => self.step_viewer(1),
            ViewerMessage::Previous => self.step_viewer(-1),
            ViewerMessage::Close => {
                self.viewer = None;

                Task::none()
            }
            ViewerMessage::ShowInChat => {
                let (Some(viewer), Some(chat)) = (self.viewer.take(), &self.open_chat) else {
                    return Task::none();
                };

                self.open_hit(chat.id.clone(), viewer.message.id)
            }
            ViewerMessage::Zoom(zoom) => {
                if let Some(viewer) = &mut self.viewer {
                    viewer.zoom = zoom;
                }

                Task::none()
            }
            ViewerMessage::Film(message) => self.update_film(message),
            ViewerMessage::Photo(id, PhotoMessage::Load) => self.load_viewed_photo(&id, true),
            ViewerMessage::Photo(id, step) => {
                let photo = self
                    .viewer
                    .as_mut()
                    .and_then(|viewer| viewer.photos.get_mut(&id));

                if let Some(photo) = photo {
                    photo.follow(step);
                }

                self.open_film()
            }
            ViewerMessage::ThumbnailsLoaded(thumbnails) => {
                if let Some(viewer) = &mut self.viewer {
                    viewer.thumbnails.extend(thumbnails);
                }

                Task::none()
            }
        }
    }

    fn step_viewer(&mut self, step: isize) -> Task<Message> {
        let Some(viewer) = &self.viewer else {
            return Task::none();
        };

        let next = viewer.place.checked_add_signed(step);
        let Some(next) = next.and_then(|place| viewer.all.get(place)) else {
            return Task::none();
        };
        let id = next.id.clone();

        self.open_viewer(&id)
    }

    fn open_viewer(&mut self, id: &str) -> Task<Message> {
        match self.read_viewed(id) {
            Ok(true) => {}
            Ok(false) => return Task::none(),
            Err(error) => {
                log::error!("failed to read a photo: {error}");
                self.show_toast("Could not open the photo");

                return Task::none();
            }
        }

        Task::batch([self.load_viewed(), self.open_film()])
    }

    // returns false when the photo is gone
    fn read_viewed(&mut self, id: &str) -> rusqlite::Result<bool> {
        let Some(chat) = &self.open_chat else {
            return Ok(false);
        };

        let all = self.store.viewables(&chat.id)?;
        let message = self.store.message(&chat.id, id)?;

        let (Some(message), Some(place)) = (message, all.iter().position(|other| other.id == id))
        else {
            return Ok(false);
        };

        let (photos, thumbnails, zoom, film) = match self.viewer.take() {
            Some(old) if old.message.id == id => (old.photos, old.thumbnails, old.zoom, old.film),
            Some(old) => (old.photos, old.thumbnails, Zoom::default(), None),
            None => Default::default(),
        };

        let mut viewer = Viewer {
            all,
            place,
            message,
            photos,
            thumbnails,
            zoom,
            film,
        };
        let neighbours = viewer.neighbours();

        viewer.photos.retain(|id, _| neighbours.contains(id));
        self.viewer = Some(viewer);

        Ok(true)
    }

    // a new photo, a star or a deletion
    pub(super) fn reload_viewer(&mut self) -> rusqlite::Result<()> {
        let Some(id) = self.viewer.as_ref().map(|viewer| viewer.message.id.clone()) else {
            return Ok(());
        };

        if !self.read_viewed(&id)? {
            self.viewer = None;
        }

        Ok(())
    }

    // everything the viewer shows now that is not here yet
    pub(super) fn load_viewed(&mut self) -> Task<Message> {
        let Some(viewer) = &self.viewer else {
            return Task::none();
        };

        let open_id = viewer.message.id.clone();
        let mut missing = Vec::new();

        for id in viewer.neighbours() {
            if !viewer.photos.contains_key(&id) {
                missing.push(id);
            }
        }

        let mut tasks = vec![self.load_thumbnails()];

        for id in missing {
            tasks.push(self.load_viewed_photo(&id, id == open_id));
        }

        Task::batch(tasks)
    }

    fn load_viewed_photo(&mut self, id: &str, is_wanted: bool) -> Task<Message> {
        let Some(request) = self.media_request(id, is_wanted) else {
            return Task::none();
        };

        let Some(viewer) = &mut self.viewer else {
            return Task::none();
        };

        let old = viewer.photos.remove(id);
        let is_video = request.source().is_ok_and(|source| source.kind.is_video());
        let (task, photo) = if is_video {
            start_fetch(request, PhotoPlace::Viewer, None, old)
        } else {
            start_load(request, PhotoPlace::Viewer, old)
        };
        let id = String::from(id);
        viewer.photos.insert(id.clone(), photo);

        task.map(move |step| Message::Viewer(ViewerMessage::Photo(id.clone(), step)))
    }

    fn load_thumbnails(&self) -> Task<Message> {
        let Some(viewer) = &self.viewer else {
            return Task::none();
        };

        let mut requests = Vec::new();

        for (viewable, _) in viewer.strip(MOST_THUMBNAILS) {
            if !viewer.thumbnails.contains_key(&viewable.id) {
                requests.extend(self.media_request(&viewable.id, false));
            }
        }

        if requests.is_empty() {
            return Task::none();
        }

        let side = (THUMBNAIL_SIDE * self.appearance.scale).round() as u32;
        let decode = async move {
            tokio::task::spawn_blocking(move || decode_thumbnails(requests, side)).await
        };

        Task::perform(decode, |result| {
            let thumbnails = result.unwrap_or_else(|error| {
                log::error!("failed to decode small photos: {error}");

                Vec::new()
            });

            Message::Viewer(ViewerMessage::ThumbnailsLoaded(thumbnails))
        })
    }
}

fn decode_thumbnails(requests: Vec<MediaRequest>, side: u32) -> Vec<(String, Option<Handle>)> {
    let mut thumbnails = Vec::new();

    for request in requests {
        let thumbnail = request.thumbnail().or_else(|| read_file(&request));
        let handle = thumbnail.and_then(|bytes| picture::decode_square(&bytes, side).ok());

        thumbnails.push((request.id, handle));
    }

    thumbnails
}

// a photo that was sent from here has no thumbnail, but its file is here
pub(super) fn read_file(request: &MediaRequest) -> Option<Vec<u8>> {
    let source = request.source().ok()?;

    if source.kind != Kind::Photo {
        return None;
    }

    std::fs::read(source.path?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::ChatMessage;
    use crate::store::{Kind, Media, NewMessage, Store};
    use std::path::Path;
    use std::sync::Arc;

    const FRIEND: &str = "1@s.whatsapp.net";

    fn app_with_photos() -> App {
        let store = Store::open(Path::new(":memory:")).expect("failed to open store");

        // more than a chat loads at once
        for number in 0..150 {
            let photo = NewMessage {
                chat: FRIEND.into(),
                id: format!("p{number}"),
                sender: FRIEND.into(),
                sent_at: number,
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
        }

        let mut app = App::new(Arc::new(store)).0;
        let _ = app.update(Message::Chat(ChatMessage::Open(FRIEND.into())));

        app
    }

    fn send(app: &mut App, message: ViewerMessage) {
        let _ = app.update(Message::Viewer(message));
    }

    fn open_id(app: &App) -> &str {
        &app.viewer.as_ref().expect("a photo is open").message.id
    }

    #[test]
    fn only_the_open_photo_and_its_neighbours_are_kept() {
        let mut app = app_with_photos();
        send(&mut app, ViewerMessage::Open("p149".into()));
        assert_eq!(app.viewer.as_ref().expect("it is open").photos.len(), 2);

        // there is none after the last one
        send(&mut app, ViewerMessage::Next);
        assert_eq!(open_id(&app), "p149");

        // further than the messages that are loaded
        for _ in 0..120 {
            send(&mut app, ViewerMessage::Previous);
        }

        assert_eq!(open_id(&app), "p29");
        assert_eq!(app.viewer.as_ref().expect("it is open").photos.len(), 3);

        let _ = app.update(Message::Escape);
        assert!(app.viewer.is_none());
        assert!(app.open_chat.is_some());
    }

    #[test]
    fn the_viewer_closes_when_its_photo_is_deleted() {
        let mut app = app_with_photos();
        send(&mut app, ViewerMessage::Open("p100".into()));

        app.store.remove_message(FRIEND, "p101").expect("failed to remove");
        app.reload();
        assert_eq!(open_id(&app), "p100");

        app.store.remove_message(FRIEND, "p100").expect("failed to remove");
        app.reload();
        assert!(app.viewer.is_none());
    }
}
