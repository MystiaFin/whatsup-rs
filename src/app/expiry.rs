use std::time::Duration;

use iced::Subscription;

use super::{App, Message};

const CHECK_EVERY: Duration = Duration::from_secs(30);

impl App {
    // disappearing messages also have to go here, together with their files
    pub(super) fn remove_expired(&mut self) {
        let now = chrono::Utc::now().timestamp();

        match self.store.remove_expired(now) {
            Ok(0) => {}
            Ok(_) => self.reload(),
            Err(error) => log::error!("failed to remove expired messages: {error}"),
        }
    }
}

pub fn watch_expiry() -> Subscription<Message> {
    iced::time::every(CHECK_EVERY).map(|_now| Message::RemoveExpired)
}
