use iced::theme::Mode;
use iced::widget::operation;
use iced::Task;

use super::{App, AppearanceMessage, LockForm, Message, Profile, SidePage};
use crate::store::{NOTIFICATIONS, Store};

pub const SETTINGS_SEARCH: &str = "settings search";

// the page behind my own picture
#[derive(Default)]
pub struct Settings {
    pub search: String,
    // none on the first page
    pub part: Option<SettingsPart>,
    pub profile: Profile,
    pub lock: LockForm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPart {
    Profile,
    Privacy,
    Lock,
    Chats,
    Notifications,
    Shortcuts,
}

#[derive(Debug, Clone)]
pub enum SettingsMessage {
    Open,
    Search(String),
    Show(SettingsPart),
    Notify(bool),
}

// they are on until someone turns them off
pub fn reads_notifications(store: &Store) -> bool {
    match store.setting(NOTIFICATIONS) {
        Ok(value) => value.as_deref() != Some("off"),
        Err(error) => {
            log::error!("failed to read whether to notify: {error}");

            true
        }
    }
}

impl App {
    pub(super) fn update_settings(&mut self, message: SettingsMessage) -> Task<Message> {
        match message {
            SettingsMessage::Open => return self.open_settings(),
            SettingsMessage::Notify(is_on) => {
                self.set_notifications(is_on);

                return Task::none();
            }
            _ => {}
        }

        let Some(SidePage::Settings(page)) = &mut self.side else {
            return Task::none();
        };

        match message {
            SettingsMessage::Search(text) => page.search = text,
            SettingsMessage::Show(part) => {
                page.part = Some(part);
                page.lock = LockForm::default();
            }
            SettingsMessage::Open | SettingsMessage::Notify(_) => {}
        }

        Task::none()
    }

    fn open_settings(&mut self) -> Task<Message> {
        self.layer = None;
        self.chat_selection = None;
        self.side = Some(SidePage::Settings(Settings::default()));

        Task::batch([
            operation::focus(SETTINGS_SEARCH),
            self.load_blocked(),
            self.load_own_profile(),
        ])
    }

    fn set_notifications(&mut self, is_on: bool) {
        self.has_notifications = is_on;
        let value = if is_on { "on" } else { "off" };

        if let Err(error) = self.store.set_setting(NOTIFICATIONS, value) {
            self.show_failure("Could not save this setting", error);
        }
    }

    // their ids and names, sorted by name
    pub fn blocked_people(&self) -> Vec<(&str, String)> {
        let mut people = Vec::new();

        for id in self.blocked.iter().flatten() {
            let name = self.store.display_name(id).unwrap_or_else(|_| id.clone());

            people.push((id.as_str(), name));
        }

        people.sort_by_key(|(_, name)| name.to_lowercase());

        people
    }
}

pub fn choose_theme(theme: Option<Mode>) -> Message {
    Message::Appearance(AppearanceMessage::Choose(theme))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::layers::tests::app_with_open_chat;

    #[test]
    fn back_leads_from_a_part_to_the_first_page_and_then_to_the_chats() {
        let mut app = app_with_open_chat();
        let _ = app.update(Message::Settings(SettingsMessage::Open));
        let _ = app.update(Message::Settings(SettingsMessage::Show(SettingsPart::Chats)));

        let _ = app.update(Message::LeaveSidePage);
        assert!(matches!(&app.side, Some(SidePage::Settings(page)) if page.part.is_none()));

        let _ = app.update(Message::LeaveSidePage);
        assert!(app.side.is_none());
    }

    #[test]
    fn notifications_stay_off_after_a_restart() {
        let mut app = app_with_open_chat();
        assert!(app.has_notifications);

        let _ = app.update(Message::Settings(SettingsMessage::Notify(false)));

        assert!(!app.has_notifications);
        assert!(!reads_notifications(&app.store));
    }
}
