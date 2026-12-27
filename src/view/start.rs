use std::sync::LazyLock;

use iced::widget::{button, center, column, container, row, svg, text};
use iced::{Center, Element, Fill};

use super::icon::{Icon, icon};
use super::{forward, search, style};
use crate::app::{App, CallsMessage, ContactMessage, FORWARD_SEARCH, Message, NewChatMessage, PersonFor, StartMessage};

const CARD_WIDTH: f32 = 440.0;

static DRAWING: LazyLock<svg::Handle> =
    LazyLock::new(|| svg::Handle::from_memory(include_bytes!("../../assets/start.svg")));

// in place of a chat while none is open
pub fn view<'a>() -> Element<'a, Message> {
    let actions = row![
        action(Icon::Document, "Send document", Message::Start(StartMessage::SendDocument)),
        action(Icon::AddPersonLine, "Add contact", Message::Contact(ContactMessage::New)),
        action(Icon::AddCall, "New call", Message::Calls(CallsMessage::Choose(PersonFor::Call))),
        action(Icon::Mail, "Invite a friend", Message::Start(StartMessage::Invite)),
    ]
    .spacing(24);

    let page = column![card(), actions].spacing(40).align_x(Center);

    container(center(page).padding(16))
        .style(style::fill(|colors| colors.rail))
        .into()
}

fn card<'a>() -> Element<'a, Message> {
    let title = text("Start a conversation").size(28);
    let details = text("Pick a chat from the list, or write to someone new.")
        .size(17)
        .center()
        .style(style::ink(|colors| colors.secondary));
    let new_chat = button(text("New chat").size(17).font(style::MEDIUM))
        .padding([9, 20])
        .style(style::soft_button)
        .on_press(Message::NewChat(NewChatMessage::Open));

    let content = column![
        svg(DRAWING.clone()).width(166).height(108),
        column![title, details].spacing(12).align_x(Center),
        new_chat,
    ]
    .spacing(36)
    .align_x(Center);

    container(content)
        .center_x(Fill)
        .max_width(CARD_WIDTH)
        .padding([56, 32])
        .style(style::start_card)
        .into()
}

pub fn action(shape: Icon, label: &str, message: Message) -> Element<'_, Message> {
    let sign = button(container(icon(shape, 28.0, |colors| colors.text)).center(Fill))
        .width(75)
        .height(60)
        .style(style::start_button)
        .on_press(message);

    column![sign, text(label).size(15)]
        .spacing(10)
        .width(120)
        .align_x(Center)
        .into()
}

// one click chooses the chat, the window for the file comes next
pub fn document_dialog<'a>(app: &'a App, wanted: &'a str) -> Element<'a, Message> {
    let title = text("Send document to").size(19).font(style::MEDIUM);
    let field = search::field(
        FORWARD_SEARCH,
        "Search",
        wanted,
        Message::Focus(FORWARD_SEARCH),
        |text| Message::Start(StartMessage::SearchChat(text)),
    );
    let chats = forward::chat_list(app, wanted, |chat| {
        button(forward::chat_name(app, chat))
            .width(Fill)
            .padding([7, 8])
            .style(style::menu_entry)
            .on_press(Message::Start(StartMessage::SendTo(chat.id.clone())))
            .into()
    });
    let cancel = container(super::dialog::cancel()).align_right(Fill);

    column![title, field, chats, cancel].spacing(14).into()
}
