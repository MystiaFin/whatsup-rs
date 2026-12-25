use iced::widget::{Column, button, center, column, container, row, scrollable, text, text_input};
use iced::{Center, Element, Fill};

use super::avatar::avatar;
use super::ellipsis::ellipsis;
use super::{style, time};
use crate::app::{App, Connection, Message};
use crate::store::Chat;
use crate::whatsapp;

const WIDTH: f32 = 320.0;
const AVATAR_SIZE: f32 = 48.0;

pub fn view(app: &App) -> Element<'_, Message> {
    let state = match app.connection {
        Connection::Connecting => "connecting",
        Connection::Syncing => "loading chats",
        Connection::Online => "online",
        Connection::Offline => "offline",
    };

    let title = row![
        text("Chats").size(20).width(Fill),
        text(state).size(13).style(style::ink(|colors| colors.secondary)),
    ]
    .align_y(Center);

    let search = text_input("Search chats", &app.search)
        .on_input(Message::Search)
        .padding(10)
        .size(14)
        .style(style::search_input);

    let header = column![title, search].spacing(12).padding(16);
    let content = column![header, chat_list(app)];

    container(content)
        .width(WIDTH)
        .height(Fill)
        .style(style::fill(|colors| colors.surface))
        .into()
}

fn chat_list(app: &App) -> Element<'_, Message> {
    let wanted = app.search.trim().to_lowercase();
    let open_id = app.open_chat.as_ref().map(|chat| chat.id.as_str());
    let mut list = Column::new().spacing(2).padding([0, 8]);
    let mut is_empty = true;

    for chat in &app.chats {
        if !chat.name.to_lowercase().contains(&wanted) {
            continue;
        }

        is_empty = false;
        list = list.push(chat_row(chat, open_id == Some(chat.id.as_str())));
    }

    if is_empty {
        let reason = if app.chats.is_empty() {
            "No chats yet"
        } else {
            "No chat with that name"
        };

        return center(text(reason).size(14).style(style::ink(|colors| colors.secondary))).into();
    }

    scrollable(list)
        .direction(style::thin_scrollbar())
        .height(Fill)
       .style(style::scrollbar).into()
}

fn chat_row(chat: &Chat, is_open: bool) -> Element<'_, Message> {
    let avatar = avatar(&chat.id, &chat.name, AVATAR_SIZE);

    let name = ellipsis(chat.name.as_str(), 16.0, |colors| colors.text);
    let time = text(time::list_label(chat.last_at))
        .size(12)
        .style(style::ink(|colors| colors.secondary));

    let last_message = ellipsis(preview(chat), 14.0, |colors| colors.secondary);

    let mut second_line = row![last_message]
        .spacing(8)
        .align_y(Center);

    if chat.unread > 0 {
        let count = text(chat.unread.to_string()).size(11);
        let badge = container(count).padding([2, 7]).style(style::badge);

        second_line = second_line.push(badge);
    }

    let first_line = row![name, time]
        .spacing(8)
        .align_y(Center);
    let lines = column![first_line, second_line].spacing(4);

    button(row![avatar, lines].spacing(12).align_y(Center))
        .width(Fill)
        .padding(10)
        .style(style::chat_row(is_open))
        .on_press_with(|| Message::OpenChat(chat.id.clone()))
        .into()
}

fn preview(chat: &Chat) -> String {
    let line = whatsapp::preview(&chat.last_text, chat.last_kind);
    if chat.last_from_me {
        return format!("You: {line}");
    }

    line.to_string()
}
