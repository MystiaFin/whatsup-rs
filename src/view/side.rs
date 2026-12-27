use iced::Element;

use super::{calls, contact_form, new_chat, new_group, settings};
use crate::app::{App, Message, SidePage};

// covers the list of chats
pub fn view<'a>(app: &'a App, page: &'a SidePage) -> Element<'a, Message> {
    match page {
        SidePage::NewChat(page) => new_chat::view(app, page),
        SidePage::Contact(form) => contact_form::view(form),
        SidePage::Calls(page) => calls::view(app, page),
        SidePage::NewGroup(page) => new_group::view(app, page),
        SidePage::Settings(page) => settings::view(app, page),
    }
}
