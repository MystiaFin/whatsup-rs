use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use iced::{Subscription, Task, task, window};

use super::super::sound::next_speed;
use super::super::{App, Message, PhotoState};
use super::{Viewer, ViewerMessage};
use crate::media::film::Film;

// the time and the bar follow this often, the pictures come by themselves
const STEP: Duration = Duration::from_millis(200);
// until the window says how much room there is
const FIRST_ROOM: (u32, u32) = (1280, 720);

// the video that is open in the viewer
pub enum OpenFilm {
    // its decoder starts, dropping it ends that
    Opening(#[allow(dead_code)] task::Handle),
    // only the thread that draws uses it, the lock is for iced's messages
    Ready(Arc<Mutex<Film>>),
    Failed,
}

#[derive(Debug, Clone)]
pub enum FilmMessage {
    // the id of its message
    Opened(String, Result<ReadyFilm, String>),
    Press,
    // 0 to 1
    Seek(f32),
    ChangeSpeed,
    ToggleSound,
    ToggleFullscreen,
    Step,
}

#[derive(Clone)]
pub struct ReadyFilm(Arc<Mutex<Film>>);

impl ReadyFilm {
    pub fn new(film: Film) -> Self {
        Self(Arc::new(Mutex::new(film)))
    }
}

impl std::fmt::Debug for ReadyFilm {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ReadyFilm")
    }
}

impl App {
    pub(super) fn update_film(&mut self, message: FilmMessage) -> Task<Message> {
        match message {
            FilmMessage::Opened(id, result) => return self.finish_opening_film(&id, result),
            FilmMessage::Press => {
                if let Some(mut film) = self.film() {
                    film.toggle();
                }
            }
            FilmMessage::Seek(share) => {
                if let Some(mut film) = self.film() {
                    let seconds = film.seconds;

                    film.seek(f64::from(share) * seconds);
                }
            }
            FilmMessage::ChangeSpeed => {
                if let Some(mut film) = self.film() {
                    let speed = next_speed(film.speed);

                    film.set_speed(speed);
                }
            }
            FilmMessage::ToggleSound => {
                self.films_are_silent = !self.films_are_silent;

                if let Some(film) = self.film() {
                    film.set_silent(self.films_are_silent);
                }
            }
            FilmMessage::ToggleFullscreen => return self.toggle_fullscreen(),
            // the view is drawn again after every message
            FilmMessage::Step => {}
        }

        Task::none()
    }

    // as soon as the file of the open video is here
    pub(super) fn open_film(&mut self) -> Task<Message> {
        let Some(viewer) = &self.viewer else {
            return Task::none();
        };

        let is_here = viewer
            .photo()
            .is_some_and(|photo| matches!(photo.state, PhotoState::Ready));

        if !viewer.message.kind.is_video() || viewer.film.is_some() || !is_here {
            return Task::none();
        }

        let id = viewer.message.id.clone();
        let Some(request) = self.media_request(&id, true) else {
            return Task::none();
        };

        let is_silent = self.films_are_silent;
        let open = async move {
            let path = request
                .load_file()
                .await
                .map_err(|problem| format!("{problem:?}"))?;

            Film::open(path, FIRST_ROOM, is_silent).await
        };

        self.pause_sound();

        let (task, handle) = Task::perform(open, move |result| {
            let film = result.map(ReadyFilm::new);

            Message::Viewer(ViewerMessage::Film(FilmMessage::Opened(id.clone(), film)))
        })
        .abortable();

        if let Some(viewer) = &mut self.viewer {
            viewer.film = Some(OpenFilm::Opening(handle.abort_on_drop()));
        }

        task
    }

    fn finish_opening_film(
        &mut self,
        id: &str,
        result: Result<ReadyFilm, String>,
    ) -> Task<Message> {
        // another one is open by now
        let Some(viewer) = self
            .viewer
            .as_mut()
            .filter(|viewer| viewer.message.id == id)
        else {
            return Task::none();
        };

        match result {
            Ok(ReadyFilm(film)) => {
                viewer.film = Some(OpenFilm::Ready(film));

                Task::none()
            }
            Err(error) => {
                viewer.film = Some(OpenFilm::Failed);
                self.show_failure("This video opens in another program", error);

                self.open_file(id)
            }
        }
    }

    pub(in crate::app) fn toggle_fullscreen(&mut self) -> Task<Message> {
        self.is_fullscreen = !self.is_fullscreen;

        let mode = if self.is_fullscreen {
            window::Mode::Fullscreen
        } else {
            window::Mode::Windowed
        };

        window::latest().and_then(move |window| window::set_mode(window, mode))
    }

    fn film(&self) -> Option<MutexGuard<'_, Film>> {
        self.viewer.as_ref()?.ready_film()
    }

    pub(in crate::app) fn watch_film(&self) -> Subscription<Message> {
        let is_playing = self
            .film()
            .is_some_and(|film| film.is_playing());

        if !is_playing {
            return Subscription::none();
        }

        iced::time::every(STEP)
            .map(|_now| Message::Viewer(ViewerMessage::Film(FilmMessage::Step)))
    }
}

impl Viewer {
    // none for a photo, and until the decoder has started
    pub fn ready_film(&self) -> Option<MutexGuard<'_, Film>> {
        match &self.film {
            Some(OpenFilm::Ready(film)) => {
                Some(film.lock().unwrap_or_else(PoisonError::into_inner))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::layers::tests::{FRIEND, app_with_open_chat};
    use super::*;
    use crate::app::PhotoMessage;
    use crate::media::movie::tests::sample;
    use crate::store::{Kind, Media, NewMessage};
    use iced::futures::executor::block_on;

    fn app_with_video() -> App {
        let mut app = app_with_open_chat();
        let video = NewMessage {
            chat: FRIEND.into(),
            id: "video".into(),
            sender: FRIEND.into(),
            sent_at: 10,
            kind: Kind::Video,
            media: Some(Media {
                proto: Some(Vec::new()),
                ..Media::default()
            }),
            ..NewMessage::default()
        };

        app.store.add_message(&video).expect("failed to add");
        app.reload();
        send(&mut app, ViewerMessage::Open("video".into()));

        app
    }

    fn send(app: &mut App, message: ViewerMessage) {
        let _ = app.update(Message::Viewer(message));
    }

    fn arrive(app: &mut App) {
        let arrived = PhotoMessage::Arrived(Ok(()));

        send(app, ViewerMessage::Photo("video".into(), arrived));
    }

    #[test]
    fn a_video_starts_once_its_file_is_here() {
        let mut app = app_with_video();
        assert!(app.viewer.as_ref().is_some_and(|viewer| viewer.film.is_none()));

        arrive(&mut app);
        assert!(app.viewer.as_ref().is_some_and(|viewer| viewer.film.is_some()));

        let film = block_on(Film::open(sample("clip.mp4"), FIRST_ROOM, false)).unwrap();
        let film = ReadyFilm::new(film);
        send(&mut app, ViewerMessage::Film(FilmMessage::Opened("video".into(), Ok(film))));
        send(&mut app, ViewerMessage::Film(FilmMessage::Press));

        assert!(app.film().is_some_and(|film| !film.is_playing()));

        // closing ends it
        let _ = app.update(Message::Escape);
        assert!(app.viewer.is_none());
    }

    #[test]
    fn an_unknown_codec_is_left_to_another_program() {
        let mut app = app_with_video();
        arrive(&mut app);

        let failed = FilmMessage::Opened("video".into(), Err("unknown codec".into()));
        send(&mut app, ViewerMessage::Film(failed));

        let is_failed = |photo: &Viewer| matches!(photo.film, Some(OpenFilm::Failed));
        assert!(app.viewer.as_ref().is_some_and(is_failed));
    }
}
