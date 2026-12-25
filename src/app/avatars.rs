use std::time::Duration;

use iced::Task;
use iced::widget::image::Handle;

use super::{App, Connection, Message};
use crate::whatsapp::{self, CachedAvatar, FetchedAvatar};

/// as long as the pause after too many questions, a broken picture is not asked for all the time
const RETRY_PAUSE: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, Clone)]
pub enum Avatar {
    Loading,
    /// none is set or it is hidden from me, the first letter stays
    Missing,
    Ready(Handle),
}

#[derive(Debug, Clone)]
pub enum AvatarMessage {
    Show,
    Loaded(CachedAvatar),
    Fetched(Result<FetchedAvatar, String>),
    Retry,
}

impl App {
    pub(super) fn update_avatar(&mut self, id: String, message: AvatarMessage) -> Task<Message> {
        match message {
            AvatarMessage::Show => self.show_avatar(id),
            AvatarMessage::Loaded(cached) => self.finish_avatar_load(id, cached),
            AvatarMessage::Fetched(result) => self.finish_avatar_fetch(id, result),
            AvatarMessage::Retry => self.retry_avatar(id),
        }
    }

    /// Asked once per person, when the picture scrolls into view.
    fn show_avatar(&mut self, id: String) -> Task<Message> {
        if self.avatars.contains_key(&id) {
            return Task::none();
        }

        self.avatars.insert(id.clone(), Avatar::Loading);

        let load = whatsapp::load_avatar(self.store.clone(), id.clone());

        Task::perform(load, move |cached| {
            Message::Avatar(id.clone(), AvatarMessage::Loaded(cached))
        })
    }

    fn finish_avatar_load(&mut self, id: String, cached: CachedAvatar) -> Task<Message> {
        if !self.avatars.contains_key(&id) {
            return Task::none();
        }

        let avatar = match cached.picture {
            Some(picture) => Avatar::Ready(picture),
            None => Avatar::Missing,
        };

        self.avatars.insert(id.clone(), avatar);

        if cached.is_fresh {
            return Task::none();
        }

        self.fetch_avatar(id)
    }

    fn fetch_avatar(&mut self, id: String) -> Task<Message> {
        let Some(client) = &self.client else {
            self.waiting_avatars.insert(id);

            return Task::none();
        };

        if self.connection != Connection::Online {
            self.waiting_avatars.insert(id);

            return Task::none();
        }

        let fetch = whatsapp::fetch_avatar(client.clone(), self.store.clone(), id.clone());

        Task::perform(fetch, move |result| {
            Message::Avatar(id.clone(), AvatarMessage::Fetched(result))
        })
    }

    fn finish_avatar_fetch(
        &mut self,
        id: String,
        result: Result<FetchedAvatar, String>,
    ) -> Task<Message> {
        // it was asked for before the device was linked again
        if !self.avatars.contains_key(&id) {
            return Task::none();
        }

        match result {
            Ok(FetchedAvatar::New(picture)) => {
                self.avatars.insert(id, Avatar::Ready(picture));
            }
            Ok(FetchedAvatar::Missing) => {
                self.avatars.insert(id, Avatar::Missing);
            }
            Ok(FetchedAvatar::Unchanged) => {}
            Err(error) => {
                log::warn!("failed to load a profile picture: {error}");
                self.waiting_avatars.insert(id.clone());

                let pause = async { tokio::time::sleep(RETRY_PAUSE).await };

                return Task::perform(pause, move |()| Message::Avatar(id.clone(), AvatarMessage::Retry));
            }
        }

        Task::none()
    }

    /// Does nothing when a new connection was faster.
    fn retry_avatar(&mut self, id: String) -> Task<Message> {
        if !self.waiting_avatars.remove(&id) {
            return Task::none();
        }

        self.fetch_avatar(id)
    }

    pub(super) fn fetch_waiting_avatars(&mut self) -> Task<Message> {
        let waiting = std::mem::take(&mut self.waiting_avatars);
        let mut fetches = Vec::new();

        for id in waiting {
            fetches.push(self.fetch_avatar(id));
        }

        Task::batch(fetches)
    }

    /// Only a picture that was on screen before is worth loading right now.
    pub(super) fn reload_avatar(&mut self, id: String) -> Task<Message> {
        if self.avatars.remove(&id).is_none() {
            return Task::none();
        }

        self.show_avatar(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::whatsapp::Update;
    use crate::store::Store;
    use std::path::Path;
    use std::sync::Arc;

    #[test]
    fn offline_pictures_wait_and_failures_are_not_missing() {
        let store = Arc::new(Store::open(Path::new(":memory:")).unwrap());
        let (mut app, _) = App::new(store.clone());
        let id = "1@s.whatsapp.net".to_string();
        let old_picture = Handle::from_rgba(1, 1, vec![0; 4]);

        let _ = app.show_avatar(id.clone());
        assert!(matches!(app.avatars[&id], Avatar::Loading));

        let outdated = CachedAvatar {
            picture: Some(old_picture),
            is_fresh: false,
        };
        let _ = app.finish_avatar_load(id.clone(), outdated);
        assert!(app.waiting_avatars.contains(&id));

        app.waiting_avatars.clear();
        let _ = app.finish_avatar_fetch(id.clone(), Err("no network".into()));
        assert!(app.waiting_avatars.contains(&id));
        assert!(matches!(app.avatars[&id], Avatar::Ready(_)));
        assert_eq!(store.avatar(&id).unwrap(), None);

        // still offline, so the next try waits for the connection again
        let _ = app.update(Message::Avatar(id.clone(), AvatarMessage::Retry));
        assert!(app.waiting_avatars.contains(&id));

        app.waiting_avatars.clear();
        let _ = app.update(Message::Avatar(id.clone(), AvatarMessage::Retry));
        assert!(app.waiting_avatars.is_empty());

        // the answer for an account that is gone
        let _ = app.apply(Update::AccountChanged);
        let _ = app.finish_avatar_fetch(id.clone(), Err("no network".into()));
        assert!(app.waiting_avatars.is_empty());
        assert!(app.avatars.is_empty());
    }
}
