mod shared;

pub use shared::{SharedPage, TILE};

use std::collections::HashMap;

use iced::Task;
use iced::widget::image::Handle;
use iced::widget::operation;

use super::{App, GroupAction, Layer, Message, Panel};
use crate::store::{self, Collection, CommonGroup, Store};
use crate::whatsapp::{self, Business, MessagePlace};

pub const INFO_FIELD: &str = "info field";
pub const MEMBER_SEARCH: &str = "member search";

const MOST_STARRED: u32 = 500;

// the page about a person or a group, next to the chat
pub struct Info {
    pub id: String,
    pub name: String,
    // none for a group, until whatsapp answers and when it is hidden from me
    pub about: Option<String>,
    // none for everyone who is not one
    pub business: Option<Business>,
    // none until it is loaded, the small one stands there so long
    pub picture: Option<Handle>,
    pub member_search: String,
    // none while nothing is being changed
    pub edit: Option<InfoEdit>,
    pub facts: InfoFacts,
    // small pictures by message id, none until one is loaded or when there is none
    pub tiles: HashMap<String, Option<Handle>>,
    // none on the first page
    pub page: Option<InfoPage>,
}

// what the store knows about the chat
#[derive(Default)]
pub struct InfoFacts {
    // i gave them a name
    pub is_saved: bool,
    pub shared_count: u32,
    pub newest_media: Vec<store::Message>,
    pub starred_count: u32,
    // seconds until new messages disappear, none when it is not known
    pub timer: Option<u32>,
    // none for a group
    pub groups: Vec<CommonGroup>,
}

pub enum InfoPage {
    Shared(SharedPage),
    Starred(Vec<store::Message>),
    // with the digits to compare, none until they are there
    Encryption(Option<Result<String, String>>),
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
    BusinessLoaded(String, Result<Option<Business>, String>),
    PictureLoaded(String, Result<Option<Handle>, String>),
    SearchMembers(String),
    Edit(InfoField),
    Type(String),
    StopEditing,
    Save,
    ShowShared(Collection),
    // the same page over all chats
    ShowEverywhere,
    // the end of the page came into sight
    ShowMore,
    ShowStarred,
    ShowEncryption,
    CodeLoaded(String, Result<String, String>),
    LeavePage,
    // a message whose small picture came into sight
    ShowTile(MessagePlace),
    TileLoaded(String, Option<Handle>),
    // a message with a picture or a document
    OpenShared(MessagePlace),
    Enlarge,
    Enlarged(Result<Option<Handle>, String>),
}

impl Info {
    pub(super) fn gather(&mut self, store: &Store) -> rusqlite::Result<()> {
        const NEWEST: u32 = 4;

        let mut shared_count = 0;

        for collection in [Collection::Media, Collection::Links, Collection::Documents] {
            shared_count += store.count(&self.id, collection)?;
        }

        let saved_name = store.saved_name(&self.id)?;

        self.facts = InfoFacts {
            is_saved: saved_name.is_some_and(|name| !name.is_empty()),
            shared_count,
            newest_media: store.collect(Some(&self.id), Collection::Media, NEWEST)?,
            starred_count: store.count(&self.id, Collection::Starred)?,
            timer: store.timer(&self.id)?,
            groups: store.common_groups(&self.id)?,
        };

        match &mut self.page {
            Some(InfoPage::Shared(page)) => page.reload(store, &self.id)?,
            Some(InfoPage::Starred(messages)) => {
                *messages = store.collect(Some(&self.id), Collection::Starred, MOST_STARRED)?;
            }
            Some(InfoPage::Encryption(_)) | None => {}
        }

        Ok(())
    }
}

impl App {
    pub(super) fn update_info(&mut self, message: InfoMessage) -> Task<Message> {
        match message {
            InfoMessage::Open(id) => return self.open_info(id),
            InfoMessage::Enlarge => return self.enlarge_picture(),
            InfoMessage::Enlarged(result) => {
                self.show_enlarged(result);

                return Task::none();
            }
            InfoMessage::ShowEncryption => return self.show_encryption(),
            InfoMessage::ShowTile(place) => return self.load_tile(place),
            InfoMessage::OpenShared(place) => return self.open_shared(place),
            _ => {}
        }

        let Some(Panel::Info(info)) = &mut self.panel else {
            return Task::none();
        };

        // it can have moved to a new id since it was asked for
        let is_shown = |id: &str| self.store.resolve(id).is_ok_and(|id| id == info.id);

        match message {
            // another page can be open by now
            InfoMessage::AboutLoaded(id, _)
            | InfoMessage::BusinessLoaded(id, _)
            | InfoMessage::PictureLoaded(id, _)
            | InfoMessage::CodeLoaded(id, _)
                if !is_shown(&id) => {}
            InfoMessage::AboutLoaded(_, Ok(about)) => info.about = about,
            InfoMessage::BusinessLoaded(_, Ok(business)) => info.business = business,
            InfoMessage::PictureLoaded(_, Ok(picture)) => info.picture = picture,
            InfoMessage::AboutLoaded(_, Err(error))
            | InfoMessage::BusinessLoaded(_, Err(error))
            | InfoMessage::PictureLoaded(_, Err(error)) => {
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
            InfoMessage::ShowShared(tab) => {
                let is_everywhere = matches!(&info.page, Some(InfoPage::Shared(page)) if page.is_everywhere);

                info.page = Some(InfoPage::Shared(SharedPage::new(tab, is_everywhere)));
                self.reload();
            }
            InfoMessage::ShowEverywhere => {
                info.page = Some(InfoPage::Shared(SharedPage::new(Collection::Media, true)));
                self.reload();
            }
            InfoMessage::ShowMore => {
                if let Some(InfoPage::Shared(page)) = &mut info.page {
                    page.show_more();
                    self.reload();
                }
            }
            InfoMessage::ShowStarred => {
                info.page = Some(InfoPage::Starred(Vec::new()));
                self.reload();
            }
            InfoMessage::CodeLoaded(_, code) => {
                if let Err(error) = &code {
                    log::warn!("failed to load a security code: {error}");
                }

                if let Some(InfoPage::Encryption(shown)) = &mut info.page {
                    *shown = Some(code);
                }
            }
            InfoMessage::LeavePage => info.page = None,
            InfoMessage::TileLoaded(id, tile) => {
                info.tiles.insert(id, tile);
            }
            // they do not need the page
            InfoMessage::Open(_)
            | InfoMessage::Enlarge
            | InfoMessage::Enlarged(_)
            | InfoMessage::ShowEncryption
            | InfoMessage::ShowTile(_)
            | InfoMessage::OpenShared(_) => {}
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

        self.panel = Some(Panel::Info(Box::new(Info {
            id: id.clone(),
            name: String::new(),
            about: None,
            business: None,
            picture: None,
            member_search: String::new(),
            edit: None,
            facts: InfoFacts::default(),
            tiles: HashMap::new(),
            page: None,
        })));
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

        let business_id = id.clone();
        let load_business = whatsapp::load_business(client.clone(), id.clone());
        let load_business = Task::perform(load_business, move |result| {
            Message::Info(InfoMessage::BusinessLoaded(business_id.clone(), result))
        });

        let load_about = whatsapp::load_about(client, id.clone());
        let load_about = Task::perform(load_about, move |result| {
            Message::Info(InfoMessage::AboutLoaded(id.clone(), result))
        });

        Task::batch([load_picture, load_business, load_about])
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

    fn show_encryption(&mut self) -> Task<Message> {
        let client = self.online_client();

        let Some(Panel::Info(info)) = &mut self.panel else {
            return Task::none();
        };

        info.page = Some(InfoPage::Encryption(None));

        // everyone in a group has a code of their own
        if info.id.ends_with("@g.us") {
            return Task::none();
        }

        let id = info.id.clone();

        let Some(client) = client else {
            let words = String::from("You are offline");
            info.page = Some(InfoPage::Encryption(Some(Err(words))));

            return Task::none();
        };

        Task::perform(whatsapp::load_security_code(client, id.clone()), move |code| {
            Message::Info(InfoMessage::CodeLoaded(id.clone(), code))
        })
    }

    fn enlarge_picture(&mut self) -> Task<Message> {
        let (Some(Panel::Info(info)), Some(client)) = (&self.panel, self.online_client()) else {
            return Task::none();
        };

        let load = whatsapp::load_whole_avatar(client, info.id.clone());
        self.layer = Some(Layer::Picture(None));

        Task::perform(load, |result| Message::Info(InfoMessage::Enlarged(result)))
    }

    fn show_enlarged(&mut self, result: Result<Option<Handle>, String>) {
        // it was closed in the meantime
        let Some(Layer::Picture(shown)) = &mut self.layer else {
            return;
        };

        match result {
            Ok(Some(picture)) => *shown = Some(picture),
            Ok(None) => self.layer = None,
            Err(error) => {
                self.layer = None;
                self.show_failure("Could not load the picture", error);
            }
        }
    }

    // returns false on the first page when nothing is being changed
    pub(super) fn step_back_in_info(&mut self) -> bool {
        match &mut self.panel {
            Some(Panel::Info(info)) => info.edit.take().is_some() || info.page.take().is_some(),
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

    #[test]
    fn a_page_of_the_info_is_left_before_the_info() {
        let mut app = app_with_open_chat();
        let send = |app: &mut App, message| drop(app.update(Message::Info(message)));

        app.store.set_starred(FRIEND, "m1", true).expect("failed to star");
        send(&mut app, InfoMessage::Open(FRIEND.into()));
        send(&mut app, InfoMessage::ShowStarred);

        let info = |app: &App| match &app.panel {
            Some(Panel::Info(info)) => (info.facts.starred_count, info.page.is_some()),
            _ => panic!("the page is open"),
        };
        assert_eq!(info(&app), (1, true));

        let _ = app.update(Message::Escape);
        assert_eq!(info(&app), (1, false));

        let _ = app.update(Message::Escape);
        assert!(app.panel.is_none());
    }
}
