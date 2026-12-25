use iced::Task;
use iced::widget::image::Handle;

use super::{App, Connection, Message};
use crate::whatsapp::{self, CachedAvatar, FetchedAvatar};

#[derive(Debug, Clone)]
pub enum Avatar {
    Loading,
    /// none is set or it is hidden from me, the first letter stays
    Missing,
    Ready(Handle),
}

impl App {
    /// Asked once per person, when the picture scrolls into view.
    pub(super) fn show_avatar(&mut self, id: String) -> Task<Message> {
        if self.avatars.contains_key(&id) {
            return Task::none();
        }

        self.avatars.insert(id.clone(), Avatar::Loading);

        let load = whatsapp::load_avatar(self.store.clone(), id.clone());

        Task::perform(load, move |cached| Message::AvatarLoaded(id.clone(), cached))
    }

    pub(super) fn finish_avatar_load(&mut self, id: String, cached: CachedAvatar) -> Task<Message> {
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
            Message::AvatarFetched(id.clone(), result)
        })
    }

    pub(super) fn finish_avatar_fetch(&mut self, id: String, result: Result<FetchedAvatar, String>) {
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
                self.waiting_avatars.insert(id);
            }
        }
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
        app.finish_avatar_fetch(id.clone(), Err("no network".into()));
        assert!(app.waiting_avatars.contains(&id));
        assert!(matches!(app.avatars[&id], Avatar::Ready(_)));
        assert_eq!(store.avatar(&id).unwrap(), None);
    }
}
