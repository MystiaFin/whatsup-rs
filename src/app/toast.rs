use std::time::{Duration, Instant};

use iced::Subscription;

use super::{App, Message};

const SHOWN_FOR: Duration = Duration::from_secs(4);
const CHECK_EVERY: Duration = Duration::from_millis(500);

// a short text at the bottom that leaves by itself
pub struct Toast {
    pub text: String,
    pub has_undo: bool,
    leaves_at: Instant,
}

impl App {
    pub(super) fn show_toast(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast {
            text: text.into(),
            has_undo: false,
            leaves_at: Instant::now() + SHOWN_FOR,
        });
    }

    // plain words for the user, the reason goes into the log
    pub(super) fn show_failure(&mut self, words: &str, error: impl std::fmt::Display) {
        log::error!("{words}: {error}");

        self.show_toast(words);
    }

    pub(super) fn show_undo_toast(&mut self, text: String, shown_for: Duration) {
        self.toast = Some(Toast {
            text,
            has_undo: true,
            leaves_at: Instant::now() + shown_for,
        });
    }

    pub(super) fn hide_old_toast(&mut self, now: Instant) {
        self.toast.take_if(|toast| toast.leaves_at <= now);
    }

    // nothing wakes the app up while there is nothing to wait for
    pub(super) fn watch_toast(&self) -> Subscription<Message> {
        if self.toast.is_none() && self.pending_deletion.is_none() {
            return Subscription::none();
        }

        iced::time::every(CHECK_EVERY).map(Message::CheckToast)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use std::path::Path;
    use std::sync::Arc;

    #[test]
    fn a_toast_leaves_after_a_moment() {
        let store = Store::open(Path::new(":memory:")).expect("failed to open store");
        let mut app = App::new(Arc::new(store)).0;
        app.show_toast("halo");

        app.hide_old_toast(Instant::now());
        assert!(app.toast.is_some());

        app.hide_old_toast(Instant::now() + SHOWN_FOR);
        assert!(app.toast.is_none());
    }
}
