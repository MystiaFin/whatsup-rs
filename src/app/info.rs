use iced::Task;
use iced::widget::image::Handle;
use iced::widget::operation;

use super::{App, GroupAction, Message, Panel};
use crate::whatsapp;

pub const INFO_FIELD: &str = "info field";
pub const MEMBER_SEARCH: &str = "member search";

// the page about a person or a group, next to the chat
pub struct Info {
    pub id: String,
    pub name: String,
    // none for a group, until whatsapp answers and when it is hidden from me
    pub about: Option<String>,
    // none until it is loaded, the small one stands there so long
    pub picture: Option<Handle>,
    pub member_search: String,
    // none while nothing is being changed
    pub edit: Option<InfoEdit>,
}

pub struct InfoEdit {
    pub field: InfoField,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InfoField {
    Name,
    Description,
}

#[derive(Debug, Clone)]
pub enum InfoMessage {
    Open(String),
    AboutLoaded(String, Result<Option<String>, String>),
    PictureLoaded(String, Result<Option<Handle>, String>),
    SearchMembers(String),
    Edit(InfoField),
    Type(String),
    StopEditing,
    Save,
}

impl App {
    pub(super) fn update_info(&mut self, message: InfoMessage) -> Task<Message> {
        if let InfoMessage::Open(id) = message {
            return self.open_info(id);
        }

        let Some(Panel::Info(info)) = &mut self.panel else {
            return Task::none();
        };

        // it can have moved to a new id since it was asked for
        let is_shown = |id: &str| self.store.resolve(id).is_ok_and(|id| id == info.id);

        match message {
            InfoMessage::Open(_) => {}
            // another page can be open by now
            InfoMessage::AboutLoaded(id, _) | InfoMessage::PictureLoaded(id, _)
                if !is_shown(&id) => {}
            InfoMessage::AboutLoaded(_, Ok(about)) => info.about = about,
            InfoMessage::PictureLoaded(_, Ok(picture)) => info.picture = picture,
            InfoMessage::AboutLoaded(_, Err(error)) | InfoMessage::PictureLoaded(_, Err(error)) => {
                log::warn!("failed to load a part of the info page: {error}");
            }
            InfoMessage::SearchMembers(text) => info.member_search = text,
            InfoMessage::Edit(field) => return self.start_info_edit(field),
            InfoMessage::Type(text) => {
                if let Some(edit) = &mut info.edit {
                    edit.text = text;
                }
            }
            InfoMessage::StopEditing => info.edit = None,
            InfoMessage::Save => return self.save_info_edit(),
        }

        Task::none()
    }

    fn open_info(&mut self, id: String) -> Task<Message> {
        self.layer = None;

        // the page stands next to a chat
        let opened = if self.open_chat.is_none() {
            self.open(id.clone())
        } else {
            Task::none()
        };

        self.panel = Some(Panel::Info(Info {
            id: id.clone(),
            name: String::new(),
            about: None,
            picture: None,
            member_search: String::new(),
            edit: None,
        }));
        self.reload();

        Task::batch([
            opened,
            self.load_info(id),
            self.load_open_group(),
            self.load_blocked(),
        ])
    }

    pub(super) fn open_person(&mut self, id: String) -> Task<Message> {
        self.layer = None;

        self.open(id)
    }

    // of the one whose page is open
    pub fn name_of(&self, id: &str) -> Option<String> {
        match &self.panel {
            Some(Panel::Info(info)) if info.id == id => Some(info.name.clone()),
            _ => None,
        }
    }

    fn load_info(&self, id: String) -> Task<Message> {
        let Some(client) = self.online_client() else {
            return Task::none();
        };

        let picture_id = id.clone();
        let load_picture = whatsapp::load_large_avatar(client.clone(), id.clone());
        let load_picture = Task::perform(load_picture, move |result| {
            Message::Info(InfoMessage::PictureLoaded(picture_id.clone(), result))
        });

        if id.ends_with("@g.us") {
            return load_picture;
        }

        let load_about = whatsapp::load_about(client, id.clone());
        let load_about = Task::perform(load_about, move |result| {
            Message::Info(InfoMessage::AboutLoaded(id.clone(), result))
        });

        Task::batch([load_picture, load_about])
    }

    // the picture of whoever is shown is another one now
    pub(super) fn reload_info_picture(&self, id: &str) -> Task<Message> {
        match &self.panel {
            Some(Panel::Info(info)) if info.id == id => self.load_info(info.id.clone()),
            _ => Task::none(),
        }
    }

    fn start_info_edit(&mut self, field: InfoField) -> Task<Message> {
        let description = self
            .open_chat
            .as_ref()
            .and_then(|chat| chat.group.as_ref())
            .and_then(|group| group.description.clone());

        let Some(Panel::Info(info)) = &mut self.panel else {
            return Task::none();
        };

        let text = match field {
            InfoField::Name => info.name.clone(),
            InfoField::Description => description.unwrap_or_default(),
        };

        info.edit = Some(InfoEdit { field, text });

        operation::focus(INFO_FIELD)
    }

    fn save_info_edit(&mut self) -> Task<Message> {
        let Some(Panel::Info(info)) = &mut self.panel else {
            return Task::none();
        };

        let Some(edit) = info.edit.take() else {
            return Task::none();
        };

        let text = String::from(edit.text.trim());

        match edit.field {
            // a group cannot be without a name
            InfoField::Name if text.is_empty() || text == info.name => Task::none(),
            InfoField::Name => self.act_on_group(GroupAction::Rename(text)),
            InfoField::Description => self.act_on_group(GroupAction::Describe(text)),
        }
    }

    // returns false when nothing was being changed
    pub(super) fn stop_editing_info(&mut self) -> bool {
        match &mut self.panel {
            Some(Panel::Info(info)) => info.edit.take().is_some(),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::layers::tests::{FRIEND, app_with_open_chat};
    use crate::whatsapp::Update;

    #[test]
    fn the_page_follows_someone_to_the_phone_number() {
        let mut app = app_with_open_chat();
        let _ = app.update(Message::Info(InfoMessage::Open("7@lid".into())));

        app.store.link_ids("7@lid", FRIEND).expect("failed to link");
        let _ = app.update(Message::WhatsApp(Update::ChatsChanged));

        // asked for with the old id
        let about = Ok(Some(String::from("Climbing")));
        let _ = app.update(Message::Info(InfoMessage::AboutLoaded("7@lid".into(), about)));

        let Some(Panel::Info(info)) = &app.panel else {
            panic!("the page is open");
        };
        assert_eq!(info.id, FRIEND);
        assert_eq!(info.about.as_deref(), Some("Climbing"));
    }
}
