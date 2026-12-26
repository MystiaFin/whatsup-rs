use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use iced::widget::operation;
use iced::{Event, Subscription, Task};

use super::{App, Message, SettingsMessage, SettingsPart, SidePage};
use crate::password;
use crate::store::{APP_LOCK, APP_LOCK_SECONDS, Store};

pub const LOCK_FIELD: &str = "lock";
pub const NEW_PASSWORD: &str = "new password";
const SHORTEST: usize = 6;
const LOOK_EVERY: Duration = Duration::from_secs(5);

// without a key or the pointer, the same as in whatsapp web
pub const LOCK_TIMES: [(&str, i64); 4] = [
    ("After 1 minute", 60),
    ("After 15 minutes", 15 * 60),
    ("After 1 hour", 60 * 60),
    ("After 4 hours", 4 * 60 * 60),
];
const USUAL_TIME: i64 = 15 * 60;

// unix seconds, 0 before the first one. a message for each move of the pointer would draw
// the window again each time
static LAST_INPUT: AtomicI64 = AtomicI64::new(0);

// hides the chats, the files on the disk stay as they are
#[derive(Default)]
pub struct Lock {
    // none while there is no password
    hash: Option<String>,
    pub seconds: i64,
    pub is_closed: bool,
    pub typed: String,
    pub is_wrong: bool,
    pub is_checking: bool,
}

// the page in the settings
#[derive(Default)]
pub struct LockForm {
    pub first: String,
    pub second: String,
    pub problem: Option<&'static str>,
    pub is_checking: bool,
}

#[derive(Debug, Clone)]
pub enum LockMessage {
    // or how to get a password, when there is none yet
    Close,
    // someone was away for that many seconds
    Returned(i64),
    Look,
    Type(String),
    Open,
    Checked(bool),

    TypeFirst(String),
    TypeSecond(String),
    TurnOn,
    // the hash of the new password
    TurnedOn(Result<String, String>),
    ChooseTime(i64),
    TurnOff,
    TurnedOff(bool),
}

impl Lock {
    // closed after a start, otherwise a restart would open it
    pub fn load(store: &Store) -> Self {
        let read = |name| {
            store.setting(name).unwrap_or_else(|error| {
                log::error!("failed to read the app lock: {error}");

                None
            })
        };
        let hash = read(APP_LOCK);
        let seconds = read(APP_LOCK_SECONDS).and_then(|seconds| seconds.parse().ok());

        Self {
            is_closed: hash.is_some(),
            hash,
            seconds: seconds.unwrap_or(USUAL_TIME),
            ..Self::default()
        }
    }

    pub fn is_on(&self) -> bool {
        self.hash.is_some()
    }

    fn is_due(&self, away: i64) -> bool {
        self.is_on() && !self.is_closed && away >= self.seconds
    }
}

// tells when it was the first sign of life after a while
pub fn notice_input(event: &Event) -> Option<Message> {
    if !matches!(event, Event::Mouse(_) | Event::Keyboard(_) | Event::Touch(_)) {
        return None;
    }

    let now = chrono::Utc::now().timestamp();
    let last = LAST_INPUT.swap(now, Ordering::Relaxed);
    let away = now - last;

    // the computer can have slept, then nothing looked at the time meanwhile
    (last > 0 && away >= LOCK_TIMES[0].1).then_some(Message::Lock(LockMessage::Returned(away)))
}

impl App {
    // somebody who may read the chats is in front of the window
    pub(super) fn is_looked_at(&self) -> bool {
        self.window_is_focused && !self.lock.is_closed
    }

    pub(super) fn watch_lock(&self) -> Subscription<Message> {
        if !self.lock.is_on() || self.lock.is_closed {
            return Subscription::none();
        }

        iced::time::every(LOOK_EVERY).map(|_now| Message::Lock(LockMessage::Look))
    }

    pub(super) fn update_lock(&mut self, message: LockMessage) -> Task<Message> {
        match message {
            LockMessage::Close if self.lock.is_on() => return self.close_lock(),
            LockMessage::Close => return self.offer_lock(),
            LockMessage::Returned(away) => return self.close_lock_after(away),
            LockMessage::Look => {
                let last = LAST_INPUT.load(Ordering::Relaxed);

                if last > 0 {
                    return self.close_lock_after(chrono::Utc::now().timestamp() - last);
                }
            }
            LockMessage::Type(text) => {
                self.lock.typed = text;
                self.lock.is_wrong = false;
            }
            LockMessage::Open => return self.check_password(),
            LockMessage::Checked(is_right) => return self.finish_check(is_right),
            LockMessage::ChooseTime(seconds) => self.choose_lock_time(seconds),
            form => return self.update_lock_form(form),
        }

        Task::none()
    }

    fn close_lock_after(&mut self, away: i64) -> Task<Message> {
        // someone is there, only without touching anything
        let is_busy = self.call.is_some() || self.new_voice.is_some();

        if is_busy || !self.lock.is_due(away) {
            return Task::none();
        }

        self.close_lock()
    }

    fn close_lock(&mut self) -> Task<Message> {
        if self.lock.is_closed {
            return Task::none();
        }

        self.lock.is_closed = true;
        self.lock.typed.clear();
        self.lock.is_wrong = false;
        self.layer = None;
        self.viewer = None;
        self.new_voice = None;
        self.toast = None;
        self.pause_sound();
        self.announce_presence();

        // they show what was written
        for chat in self.notified_chats.drain() {
            self.notifier.close(chat);
        }

        if self.is_fullscreen {
            return self.toggle_fullscreen();
        }

        Task::none()
    }

    fn offer_lock(&mut self) -> Task<Message> {
        let open = self.update_settings(SettingsMessage::Open);
        let show = self.update_settings(SettingsMessage::Show(SettingsPart::Lock));

        open.chain(show).chain(operation::focus(NEW_PASSWORD))
    }

    fn check_password(&mut self) -> Task<Message> {
        let Some(hash) = self.lock.hash.clone().filter(|_| !self.lock.is_checking) else {
            return Task::none();
        };

        self.lock.is_checking = true;

        check(std::mem::take(&mut self.lock.typed), hash, LockMessage::Checked)
    }

    fn finish_check(&mut self, is_right: bool) -> Task<Message> {
        self.lock.is_checking = false;
        self.lock.is_wrong = !is_right;

        if !is_right {
            return operation::focus(LOCK_FIELD);
        }

        self.open_lock();

        self.mark_open_chat_read()
    }

    fn open_lock(&mut self) {
        self.lock.is_closed = false;
        self.layer = None;
        LAST_INPUT.store(chrono::Utc::now().timestamp(), Ordering::Relaxed);
        self.announce_presence();
    }

    fn choose_lock_time(&mut self, seconds: i64) {
        self.lock.seconds = seconds;

        if let Err(error) = self.store.set_setting(APP_LOCK_SECONDS, &seconds.to_string()) {
            self.show_failure("Could not save this setting", error);
        }
    }

    // the phone was used to link this device again, so whoever did it may read the chats
    pub(super) fn forget_lock(&mut self) {
        for name in [APP_LOCK, APP_LOCK_SECONDS] {
            if let Err(error) = self.store.remove_setting(name) {
                log::error!("failed to remove the app lock: {error}");
            }
        }

        self.open_lock();
        self.lock = Lock::load(&self.store);
    }

    fn update_lock_form(&mut self, message: LockMessage) -> Task<Message> {
        if let LockMessage::TurnedOn(Ok(hash)) = message {
            self.save_lock(hash);

            return Task::none();
        }

        if let LockMessage::TurnedOff(true) = message {
            self.forget_lock();
            self.show_toast("App lock is off");
        }

        let hash = self.lock.hash.clone();
        let Some(SidePage::Settings(page)) = &mut self.side else {
            return Task::none();
        };
        let form = &mut page.lock;

        match message {
            LockMessage::TypeFirst(text) => {
                form.first = text;
                form.problem = None;
            }
            LockMessage::TypeSecond(text) => {
                form.second = text;
                form.problem = None;
            }
            LockMessage::TurnOn => {
                form.problem = form.find_problem();

                if form.problem.is_some() || form.is_checking {
                    return Task::none();
                }

                form.is_checking = true;
                let password = std::mem::take(&mut form.first);
                form.second.clear();
                let hash = async { tokio::task::spawn_blocking(move || password::hash(&password)).await };

                return Task::perform(hash, |hash| {
                    let hash = hash.unwrap_or_else(|error| Err(error.to_string()));

                    Message::Lock(LockMessage::TurnedOn(hash))
                });
            }
            LockMessage::TurnedOn(result) => {
                log::error!("failed to hash a password: {result:?}");
                form.is_checking = false;
                form.problem = Some("The password could not be saved");
            }
            LockMessage::TurnOff => {
                let Some(hash) = hash.filter(|_| !form.is_checking) else {
                    return Task::none();
                };

                form.is_checking = true;

                return check(std::mem::take(&mut form.first), hash, LockMessage::TurnedOff);
            }
            LockMessage::TurnedOff(is_right) => {
                form.is_checking = false;
                form.problem = (!is_right).then_some("This password is wrong");
            }
            _ => {}
        }

        Task::none()
    }

    fn save_lock(&mut self, hash: String) {
        if let Some(SidePage::Settings(page)) = &mut self.side {
            page.lock = LockForm::default();
        }

        if let Err(error) = self.store.set_setting(APP_LOCK, &hash) {
            self.show_failure("Could not save the password", error);

            return;
        }

        self.lock.hash = Some(hash);
        self.show_toast("App lock is on");
    }
}

impl LockForm {
    fn find_problem(&self) -> Option<&'static str> {
        if self.first.chars().count() < SHORTEST {
            return Some("Use at least 6 letters or digits");
        }

        (self.first != self.second).then_some("The two passwords are not the same")
    }
}

// slow on purpose, so not where the window is drawn
fn check(password: String, hash: String, answer: fn(bool) -> LockMessage) -> Task<Message> {
    let check = async { tokio::task::spawn_blocking(move || password::fits(&password, &hash)).await };

    Task::perform(check, move |result| Message::Lock(answer(result.unwrap_or(false))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::layers::tests::{FRIEND, app_with_open_chat};
    use crate::app::SearchMessage;
    use crate::whatsapp::{Incoming, Update};

    fn send(app: &mut App, message: LockMessage) {
        let _ = app.update(Message::Lock(message));
    }

    fn locked_app() -> App {
        let mut app = app_with_open_chat();
        app.window_is_focused = true;
        send(&mut app, LockMessage::TurnedOn(Ok("1$00$00".into())));
        send(&mut app, LockMessage::Close);

        app
    }

    #[test]
    fn nothing_reacts_behind_the_lock() {
        let mut app = locked_app();
        assert!(app.lock.is_closed && !app.is_looked_at());

        let _ = app.update(Message::Search(SearchMessage::ShowInChat));
        let _ = app.update(Message::Escape);
        assert!(app.panel.is_none());
        assert!(app.open_chat.is_some());

        send(&mut app, LockMessage::Checked(false));
        assert!(app.lock.is_closed && app.lock.is_wrong);

        send(&mut app, LockMessage::Checked(true));
        assert!(!app.lock.is_closed);
    }

    #[test]
    fn it_closes_after_the_chosen_time_and_after_a_restart() {
        let mut app = locked_app();
        send(&mut app, LockMessage::Checked(true));
        send(&mut app, LockMessage::ChooseTime(60));

        send(&mut app, LockMessage::Returned(59));
        assert!(!app.lock.is_closed);

        send(&mut app, LockMessage::Returned(60));
        assert!(app.lock.is_closed);

        let after_restart = Lock::load(&app.store);
        assert!(after_restart.is_closed);
        assert_eq!(after_restart.seconds, 60);
    }

    #[test]
    fn a_notification_says_nothing_about_a_hidden_message() {
        let app = locked_app();
        let notice = app.describe(Incoming {
            chat: FRIEND.into(),
            title: "Ana Example".into(),
            body: "halo".into(),
            muted: false,
        });

        assert_eq!((notice.title.as_str(), notice.body.as_str()), ("Whatsup", "New message"));
        assert!(notice.picture.is_none());
    }

    #[test]
    fn a_forgotten_password_goes_only_when_the_phone_links_again() {
        let mut app = locked_app();
        let _ = app.update(Message::LinkAgain);
        assert!(app.lock.is_closed);

        let _ = app.update(Message::WhatsApp(Update::Paired));
        assert!(!app.lock.is_closed && !app.lock.is_on());
        assert!(!Lock::load(&app.store).is_on());
    }

    #[test]
    fn a_new_password_is_long_enough_and_typed_twice() {
        let form = |first: &str, second: &str| LockForm {
            first: first.into(),
            second: second.into(),
            ..LockForm::default()
        };

        assert!(form("short", "short").find_problem().is_some());
        assert!(form("long enough", "long enougj").find_problem().is_some());
        assert!(form("long enough", "long enough").find_problem().is_none());
    }
}
