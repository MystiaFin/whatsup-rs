use std::path::PathBuf;

use iced::Task;

use super::{App, Dialog, Layer, Message, file_window};
use crate::whatsapp::{self, Group, GroupChange, Member, Update};

// what happens to the group that is open
#[derive(Debug, Clone, PartialEq)]
pub enum GroupAction {
    Rename(String),
    // an empty one takes it away
    Describe(String),
    ChoosePicture,
    // the id of the group, another chat can be open by now
    SetPicture(String, PathBuf),
    MakeAdmin(Member),
    DismissAdmin(Member),
    Remove(Member),
}

impl App {
    // the server only tells about a group when it is asked
    pub(super) fn load_open_group(&self) -> Task<Message> {
        let (Some(chat), Some(client)) = (&self.open_chat, self.online_client()) else {
            return Task::none();
        };

        if !chat.is_group {
            return Task::none();
        }

        let id = chat.id.clone();
        let load = whatsapp::load_group(client, self.store.clone(), id.clone());

        Task::perform(load, move |result| Message::GroupLoaded(id.clone(), result))
    }

    pub(super) fn finish_group_load(&mut self, id: &str, result: Result<Group, String>) {
        // another chat can be open by now
        let Some(chat) = self.open_chat.as_mut().filter(|chat| chat.id == id) else {
            return;
        };

        match result {
            Ok(group) => {
                chat.group = Some(group);
                // the name and whether i am still in it
                self.reload();
            }
            Err(error) => log::warn!("failed to load a group: {error}"),
        }
    }

    // of the open group, none when they are gone
    pub fn member(&self, id: &str) -> Option<&Member> {
        let group = self.open_chat.as_ref()?.group.as_ref()?;

        group.members.iter().find(|member| member.id == id)
    }

    pub(super) fn act_on_group(&mut self, action: GroupAction) -> Task<Message> {
        let layer = self.layer.take();
        let was_asked = matches!(layer, Some(Layer::Dialog(Dialog::RemoveMember(_))));

        if let GroupAction::Remove(member) = &action
            && !was_asked
        {
            self.layer = Some(Layer::Dialog(Dialog::RemoveMember(member.clone())));

            return Task::none();
        }

        let Some(open_id) = self.open_chat.as_ref().map(|chat| chat.id.clone()) else {
            return Task::none();
        };

        let id = match &action {
            GroupAction::SetPicture(id, _) => id.clone(),
            _ => open_id,
        };

        let Some(client) = self.online_client() else {
            return self.say_offline();
        };

        let change = GroupChange {
            client,
            store: self.store.clone(),
            id: id.clone(),
        };

        match action {
            GroupAction::Rename(name) => {
                group_task(id, change.rename(name), "Could not change the name")
            }
            GroupAction::Describe(description) => group_task(
                id,
                change.describe(description),
                "Could not change the description",
            ),
            GroupAction::ChoosePicture => file_window::pick_image(move |path| {
                Message::ActOnGroup(GroupAction::SetPicture(id, path))
            }),
            GroupAction::SetPicture(_, path) => {
                let has_changed = Message::WhatsApp(Update::AvatarChanged(id.clone()));

                group_task(id, change.set_picture(path), "Could not change the picture")
                    .chain(Task::done(has_changed))
            }
            GroupAction::MakeAdmin(member) => group_task(
                id,
                change.set_admin(member.address, true),
                "Could not make this member an admin",
            ),
            GroupAction::DismissAdmin(member) => group_task(
                id,
                change.set_admin(member.address, false),
                "Could not dismiss this admin",
            ),
            GroupAction::Remove(member) => group_task(
                id,
                change.remove(member.address),
                "Could not remove this member",
            ),
        }
    }

    pub(super) fn finish_group_change(
        &mut self,
        id: &str,
        result: Result<(), String>,
    ) -> Task<Message> {
        if let Err(words) = result {
            self.show_toast(words);

            return Task::none();
        }

        if self.open_chat.as_ref().is_none_or(|chat| chat.id != id) {
            return Task::none();
        }

        self.load_open_group()
    }
}

fn group_task<Error>(
    id: String,
    change: impl Future<Output = Result<(), Error>> + Send + 'static,
    failure: &'static str,
) -> Task<Message>
where
    Error: std::fmt::Display + Send + 'static,
{
    Task::perform(change, move |result| {
        let result = result.map_err(|error| {
            log::warn!("{failure}: {error}");

            String::from(failure)
        });

        Message::GroupChanged(id.clone(), result)
    })
}
