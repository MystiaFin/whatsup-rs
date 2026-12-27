use iced::widget::{Column, Row, button, checkbox, column, container, row, scrollable, text, text_input};
use iced::{Center, Element, Fill};

use super::avatar::avatar;
use super::ellipsis::ellipsis;
use super::hint::hinted_above;
use super::icon::{Icon, icon};
use super::{dialog, search, style};
use crate::app::{App, FORWARD_SEARCH, ForwardDialog, ForwardMessage, MOST_CHATS, Message};
use crate::phone::is_in_name;
use crate::store::Chat;

const LIST_HEIGHT: f32 = 340.0;
const AVATAR_SIZE: f32 = 40.0;

pub fn view<'a>(app: &'a App, forward: &'a ForwardDialog) -> Element<'a, Message> {
    let title = match forward.ids.len() {
        _ if forward.contact.is_some() => String::from("Send contact to"),
        1 => String::from("Forward message to"),
        count => format!("Forward {count} messages to"),
    };
    let title = text(title).size(19).font(style::MEDIUM);

    let field = search::field(
        FORWARD_SEARCH,
        "Search",
        &forward.search,
        Message::Focus(FORWARD_SEARCH),
        |text| Message::Forward(ForwardMessage::Search(text)),
    );

    let chats = chat_list(app, &forward.search, |chat| chat_row(app, forward, chat));

    let mut content = column![title, field, chats].spacing(14);

    if forward.to_chats.len() == MOST_CHATS {
        let limit = text(format!("You can forward to {MOST_CHATS} chats at a time"))
            .size(13)
            .style(style::ink(|colors| colors.secondary));

        content = content.push(limit);
    }

    content.push(send_line(forward)).into()
}

// all chats with this in their name
pub fn chat_list<'a>(
    app: &'a App,
    search: &str,
    row: impl Fn(&'a Chat) -> Element<'a, Message>,
) -> Element<'a, Message> {
    let wanted = search.trim().to_lowercase();
    let mut chats = Column::new();

    for chat in &app.chats {
        if is_in_name(&chat.name, &wanted) {
            chats = chats.push(row(chat));
        }
    }

    scrollable(chats)
        .direction(style::scrollbar_of(6.0))
        .height(LIST_HEIGHT)
        .style(style::hidden_scrollbar)
        .into()
}

pub fn chat_name<'a>(app: &'a App, chat: &'a Chat) -> Row<'a, Message> {
    let name = ellipsis(chat.name.as_str(), 15.0, |colors| colors.text);

    row![avatar(app, &chat.id, &chat.name, AVATAR_SIZE), name]
        .spacing(14)
        .align_y(Center)
}

fn send_line(forward: &ForwardDialog) -> Element<'_, Message> {
    if forward.to_chats.is_empty() {
        return container(dialog::cancel()).align_right(Fill).into();
    }

    let note = text_input("Add a message", &forward.note)
        .on_input(|text| Message::Forward(ForwardMessage::Note(text)))
        .on_submit(Message::Forward(ForwardMessage::Send))
        .size(15)
        .style(style::search_input);
    let note = container(note)
        .padding([2, 12])
        .width(Fill)
        .style(style::search_field);

    let send = button(icon(Icon::Send, 20.0, |colors| colors.on_accent))
        .padding(10)
        .style(style::accent_button)
        .on_press(Message::Forward(ForwardMessage::Send));
    let send = hinted_above(send, "Send");

    row![note, send].spacing(10).align_y(Center).into()
}

fn chat_row<'a>(app: &'a App, forward: &ForwardDialog, chat: &'a Chat) -> Element<'a, Message> {
    let is_chosen = forward.to_chats.contains(&chat.id);
    let mark = checkbox(is_chosen).size(18).style(style::check_mark);
    let line = row![mark, chat_name(app, chat)].spacing(14).align_y(Center);

    button(line)
        .width(Fill)
        .padding([7, 8])
        .style(style::menu_entry)
        .on_press(Message::Forward(ForwardMessage::Toggle(chat.id.clone())))
        .into()
}
