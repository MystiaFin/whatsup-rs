use std::path::PathBuf;

use iced::widget::image::Handle;
use iced::widget::operation;
use iced::{Task, clipboard};

use super::{App, Message, SidePage, file_window};
use crate::phone::format_phone;
use crate::store::OWN_NUMBER;
use crate::whatsapp::{self, Update, Username};

pub const PROFILE_FIELD: &str = "profile field";

// what others see of me
#[derive(Default)]
pub struct Profile {
    pub about: Option<String>,
    pub username: Option<Username>,
    // the small one stands there until it is loaded
    pub picture: Option<Handle>,
    // none while nothing is being changed
    pub edit: Option<ProfileEdit>,
}

pub struct ProfileEdit {
    pub field: ProfileField,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileField {
    About,
    Name,
}

impl ProfileField {
    // the same limits as whatsapp
    fn longest(self) -> usize {
        match self {
            ProfileField::About => 139,
            ProfileField::Name => 25,
        }
    }
}

#[derive(Debug, Clone)]
pub enum ProfileMessage {
    AboutLoaded(Result<Option<String>, String>),
    UsernameLoaded(Result<Option<Username>, String>),
    PictureLoaded(Result<Option<Handle>, String>),
    Edit(ProfileField),
    Type(String),
    StopEditing,
    Save,
    // what was written, and what whatsapp said
    Saved(ProfileField, String, Result<(), String>),
    ChoosePicture,
    SetPicture(PathBuf),
    PictureSet(Result<(), String>),
    CopyNumber,
}

impl App {
    // it stands beside my name in quotes
    pub(super) fn load_own_username(&self) -> Task<Message> {
        let Some(client) = self.online_client() else {
            return Task::none();
        };

        Task::perform(whatsapp::load_username(client), |result| {
            let username = result.unwrap_or_else(|error| {
                log::warn!("failed to load my username: {error}");

                None
            });

            Message::OwnUsername(username.map(|username| username.name))
        })
    }

    pub(super) fn update_profile(&mut self, message: ProfileMessage) -> Task<Message> {
        match message {
            ProfileMessage::Edit(field) => return self.start_profile_edit(field),
            ProfileMessage::Save => return self.save_profile_edit(),
            ProfileMessage::Saved(_, _, Err(error)) => {
                self.show_failure("Could not change your profile", error);
            }
            ProfileMessage::ChoosePicture => {
                return file_window::pick_image(|path| {
                    Message::Profile(ProfileMessage::SetPicture(path))
                });
            }
            ProfileMessage::SetPicture(path) => return self.set_own_picture(path),
            ProfileMessage::PictureSet(result) => return self.finish_own_picture(result),
            ProfileMessage::CopyNumber => {
                let Some(number) = self.own_number() else {
                    return Task::none();
                };

                self.show_toast("Phone number copied");

                return clipboard::write(number);
            }
            other => self.fill_profile(other),
        }

        Task::none()
    }

    // the page can be closed by now
    fn fill_profile(&mut self, message: ProfileMessage) {
        let Some(profile) = self.profile_mut() else {
            return;
        };

        match message {
            ProfileMessage::AboutLoaded(Ok(about)) => profile.about = about,
            ProfileMessage::UsernameLoaded(Ok(username)) => profile.username = username,
            ProfileMessage::PictureLoaded(Ok(picture)) => profile.picture = picture,
            ProfileMessage::AboutLoaded(Err(error))
            | ProfileMessage::UsernameLoaded(Err(error))
            | ProfileMessage::PictureLoaded(Err(error)) => {
                log::warn!("failed to load a part of my profile: {error}");
            }
            ProfileMessage::Type(text) => {
                if let Some(edit) = &mut profile.edit {
                    edit.text = text.chars().take(edit.field.longest()).collect();
                }
            }
            ProfileMessage::StopEditing => profile.edit = None,
            ProfileMessage::Saved(field, text, Ok(())) => {
                profile.edit = None;

                if field == ProfileField::About {
                    profile.about = Some(text).filter(|about| !about.is_empty());
                }
            }
            _ => {}
        }
    }

    fn profile_mut(&mut self) -> Option<&mut Profile> {
        match &mut self.side {
            Some(SidePage::Settings(page)) => Some(&mut page.profile),
            _ => None,
        }
    }

    pub(super) fn load_own_profile(&self) -> Task<Message> {
        let (Some(client), Some(id)) = (self.online_client(), self.own_id.clone()) else {
            return Task::none();
        };

        let load_username = whatsapp::load_username(client.clone());

        Task::batch([
            self.load_own_picture(),
            Task::perform(whatsapp::load_about(client, id), |result| {
                Message::Profile(ProfileMessage::AboutLoaded(result))
            }),
            Task::perform(load_username, |result| {
                let result = result.map_err(|error| error.to_string());

                Message::Profile(ProfileMessage::UsernameLoaded(result))
            }),
        ])
    }

    fn load_own_picture(&self) -> Task<Message> {
        let (Some(client), Some(id)) = (self.online_client(), self.own_id.clone()) else {
            return Task::none();
        };

        Task::perform(whatsapp::load_large_avatar(client, id), |result| {
            Message::Profile(ProfileMessage::PictureLoaded(result))
        })
    }

    fn start_profile_edit(&mut self, field: ProfileField) -> Task<Message> {
        let name = self.own_name();

        let Some(profile) = self.profile_mut() else {
            return Task::none();
        };

        let text = match field {
            ProfileField::About => profile.about.clone().unwrap_or_default(),
            ProfileField::Name => name,
        };

        profile.edit = Some(ProfileEdit { field, text });

        operation::focus(PROFILE_FIELD)
    }

    // the field stays open until whatsapp has it, so nothing typed gets lost
    fn save_profile_edit(&mut self) -> Task<Message> {
        let client = self.online_client();

        let Some(edit) = self.profile_mut().and_then(|profile| profile.edit.as_ref()) else {
            return Task::none();
        };

        let field = edit.field;
        let text = String::from(edit.text.trim());

        // nobody can be without a name
        if field == ProfileField::Name && text.is_empty() {
            return Task::none();
        }

        let Some(client) = client else {
            return self.say_offline();
        };

        let saved = text.clone();
        let save = async move {
            let result = match field {
                ProfileField::About => whatsapp::set_own_about(client, text).await,
                ProfileField::Name => whatsapp::set_own_name(client, text).await,
            };

            result.map_err(|error| error.to_string())
        };

        Task::perform(save, move |result| {
            Message::Profile(ProfileMessage::Saved(field, saved.clone(), result))
        })
    }

    // returns false when nothing was being changed
    pub(super) fn stop_editing_profile(&mut self) -> bool {
        self.profile_mut()
            .is_some_and(|profile| profile.edit.take().is_some())
    }

    fn set_own_picture(&mut self, path: PathBuf) -> Task<Message> {
        let (Some(client), Some(id)) = (self.online_client(), self.own_id.clone()) else {
            return self.say_offline();
        };

        let change = whatsapp::set_own_picture(client, self.store.clone(), id, path);

        Task::perform(change, |result| {
            let result = result.map_err(|error| error.to_string());

            Message::Profile(ProfileMessage::PictureSet(result))
        })
    }

    fn finish_own_picture(&mut self, result: Result<(), String>) -> Task<Message> {
        if let Err(error) = result {
            self.show_failure("Could not change your picture", error);

            return Task::none();
        }

        let Some(id) = self.own_id.clone() else {
            return Task::none();
        };

        Task::batch([
            Task::done(Message::WhatsApp(Update::AvatarChanged(id))),
            self.load_own_picture(),
        ])
    }

    pub fn own_number(&self) -> Option<String> {
        let number = self.store.setting(OWN_NUMBER).ok()??;
        let digits = number.split(['@', ':']).next()?.trim_start_matches('+');

        Some(format_phone(digits))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::layers::tests::app_with_open_chat;
    use crate::app::{SettingsMessage, SettingsPart};

    fn send(app: &mut App, message: ProfileMessage) {
        let _ = app.update(Message::Profile(message));
    }

    fn profile(app: &App) -> &Profile {
        match &app.side {
            Some(SidePage::Settings(page)) => &page.profile,
            _ => panic!("the page is closed"),
        }
    }

    #[test]
    fn what_i_typed_stays_until_whatsapp_has_it() {
        let mut app = app_with_open_chat();
        let _ = app.update(Message::Settings(SettingsMessage::Open));
        let _ = app.update(Message::Settings(SettingsMessage::Show(SettingsPart::Profile)));
        send(&mut app, ProfileMessage::Edit(ProfileField::About));
        send(&mut app, ProfileMessage::Type("Climbing".into()));

        let saved = |result| ProfileMessage::Saved(ProfileField::About, "Climbing".into(), result);
        send(&mut app, saved(Err("no answer".into())));
        assert_eq!(profile(&app).edit.as_ref().unwrap().text, "Climbing");

        send(&mut app, saved(Ok(())));
        assert!(profile(&app).edit.is_none());
        assert_eq!(profile(&app).about.as_deref(), Some("Climbing"));
    }

    #[test]
    fn a_name_is_not_longer_than_whatsapp_allows() {
        let mut app = app_with_open_chat();
        let _ = app.update(Message::Settings(SettingsMessage::Open));
        send(&mut app, ProfileMessage::Edit(ProfileField::Name));
        send(&mut app, ProfileMessage::Type("a".repeat(40)));

        assert_eq!(profile(&app).edit.as_ref().unwrap().text.len(), 25);
    }
}
