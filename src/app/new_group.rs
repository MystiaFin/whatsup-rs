use std::path::PathBuf;

use iced::Task;
use iced::widget::image::Handle;
use iced::widget::operation;

use super::{App, Message, SidePage, file_window};
use crate::picture;
use crate::store::Contact;
use crate::whatsapp::{self, GroupToCreate};

pub const GROUP_SEARCH: &str = "group search";
pub const GROUP_NAME: &str = "group name";
// the same limit as whatsapp
pub const LONGEST_GROUP_NAME: usize = 100;

#[derive(Default)]
pub struct NewGroup {
    pub search: String,
    pub contacts: Vec<Contact>,
    pub members: Vec<Contact>,
    // none while the members are chosen
    pub details: Option<GroupDetails>,
}

#[derive(Default)]
pub struct GroupDetails {
    pub name: String,
    pub picture: Option<GroupPicture>,
    // seconds, 0 for ever
    pub timer: u32,
    pub is_creating: bool,
}

#[derive(Clone)]
pub struct GroupPicture {
    jpeg: Vec<u8>,
    pub shown: Handle,
}

impl std::fmt::Debug for GroupPicture {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("GroupPicture")
    }
}

#[derive(Debug, Clone)]
pub enum NewGroupMessage {
    Open,
    Search(String),
    Toggle(Contact),
    ShowDetails,
    Name(String),
    ChoosePicture,
    ReadPicture(PathBuf),
    PictureRead(Result<GroupPicture, String>),
    Timer(u32),
    Create,
    // the id of the group, and whether its picture is missing
    Created(Result<(String, bool), String>),
}

impl App {
    pub(super) fn update_new_group(&mut self, message: NewGroupMessage) -> Task<Message> {
        match message {
            NewGroupMessage::Open => {
                self.layer = None;
                self.chat_selection = None;
                self.side = Some(SidePage::NewGroup(NewGroup::default()));
                self.reload();

                return operation::focus(GROUP_SEARCH);
            }
            NewGroupMessage::Created(result) => return self.finish_group(result),
            NewGroupMessage::Create => return self.create_group(),
            _ => {}
        }

        let Some(SidePage::NewGroup(page)) = &mut self.side else {
            return Task::none();
        };

        match message {
            NewGroupMessage::Search(text) => page.search = text,
            NewGroupMessage::Toggle(contact) => {
                page.toggle(contact);

                return operation::focus(GROUP_SEARCH);
            }
            NewGroupMessage::ShowDetails if !page.members.is_empty() => {
                page.details = Some(GroupDetails::default());

                return operation::focus(GROUP_NAME);
            }
            other => return self.update_group_details(other),
        }

        Task::none()
    }

    fn update_group_details(&mut self, message: NewGroupMessage) -> Task<Message> {
        let Some(SidePage::NewGroup(NewGroup { details: Some(details), .. })) = &mut self.side else {
            return Task::none();
        };

        match message {
            NewGroupMessage::Name(name) => {
                details.name = name.chars().take(LONGEST_GROUP_NAME).collect();
            }
            NewGroupMessage::ChoosePicture => {
                return file_window::pick_image(|path| {
                    Message::NewGroup(NewGroupMessage::ReadPicture(path))
                });
            }
            NewGroupMessage::ReadPicture(path) => {
                return Task::perform(read_picture(path), |result| {
                    Message::NewGroup(NewGroupMessage::PictureRead(result))
                });
            }
            NewGroupMessage::PictureRead(Ok(picture)) => details.picture = Some(picture),
            NewGroupMessage::PictureRead(Err(error)) => {
                self.show_failure("The picture could not be read", error);
            }
            NewGroupMessage::Timer(seconds) => details.timer = seconds,
            _ => {}
        }

        Task::none()
    }

    fn create_group(&mut self) -> Task<Message> {
        let client = self.online_client();

        let Some(SidePage::NewGroup(NewGroup { details: Some(details), members, .. })) = &mut self.side
        else {
            return Task::none();
        };

        let name = details.name.trim();

        if details.is_creating || name.is_empty() || members.is_empty() {
            return Task::none();
        }

        let group = GroupToCreate {
            name: String::from(name),
            members: members.iter().map(|member| member.id.clone()).collect(),
            picture: details.picture.as_ref().map(|picture| picture.jpeg.clone()),
            timer: details.timer,
        };

        let Some(client) = client else {
            return self.say_offline();
        };

        // a second click would make a second group
        details.is_creating = true;

        let create = whatsapp::create_group(client, self.store.clone(), group);

        Task::perform(create, |result| {
            let result = result.map(|group| (group.id, group.lacks_picture));

            Message::NewGroup(NewGroupMessage::Created(result))
        })
    }

    fn finish_group(&mut self, result: Result<(String, bool), String>) -> Task<Message> {
        let (id, lacks_picture) = match result {
            Ok(created) => created,
            Err(error) => {
                if let Some(SidePage::NewGroup(NewGroup { details: Some(details), .. })) = &mut self.side {
                    details.is_creating = false;
                }

                self.show_failure("The group could not be created", error);

                return Task::none();
            }
        };

        if lacks_picture {
            self.show_toast("The group is there, but its picture could not be set");
        }

        if matches!(self.side, Some(SidePage::NewGroup(_))) {
            self.side = None;
        }

        self.reload();

        self.open(id)
    }
}

impl NewGroup {
    pub fn has(&self, contact: &Contact) -> bool {
        self.members.iter().any(|member| member.id == contact.id)
    }

    fn toggle(&mut self, contact: Contact) {
        if self.has(&contact) {
            self.members.retain(|member| member.id != contact.id);
        } else {
            self.members.push(contact);
        }

        self.search.clear();
    }
}

async fn read_picture(path: PathBuf) -> Result<GroupPicture, String> {
    let read = move || {
        let jpeg = whatsapp::prepare_avatar(path)?;
        let shown = picture::decode_large_avatar(&jpeg)?;

        Ok(GroupPicture { jpeg, shown })
    };

    tokio::task::spawn_blocking(read).await.map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::layers::tests::app_with_open_chat;
    use crate::whatsapp::Update;

    fn send(app: &mut App, message: NewGroupMessage) {
        let _ = app.update(Message::NewGroup(message));
    }

    fn page(app: &App) -> &NewGroup {
        match &app.side {
            Some(SidePage::NewGroup(page)) => page,
            _ => panic!("the page is open"),
        }
    }

    #[test]
    fn a_group_needs_members_and_a_name() {
        let mut app = app_with_open_chat();
        let ana = Contact {
            id: "1@s.whatsapp.net".into(),
            name: "Ana".into(),
        };
        send(&mut app, NewGroupMessage::Open);
        send(&mut app, NewGroupMessage::ShowDetails);
        assert!(page(&app).details.is_none());

        send(&mut app, NewGroupMessage::Toggle(ana.clone()));
        send(&mut app, NewGroupMessage::ShowDetails);
        send(&mut app, NewGroupMessage::Name("  ".into()));
        let _ = app.update(Message::WhatsApp(Update::Connected));
        send(&mut app, NewGroupMessage::Create);
        assert!(page(&app).details.as_ref().is_some_and(|details| !details.is_creating));

        // back to the members, which are still chosen
        let _ = app.update(Message::LeaveSidePage);
        assert!(page(&app).has(&ana));
    }
}
