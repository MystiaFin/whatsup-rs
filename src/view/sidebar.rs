use chrono::{DateTime, Local, TimeZone};
use iced::widget::{Column, button, center, column, container, row, scrollable, text, text_input};
use iced::{Center, Element, Fill};

use super::style;
use crate::app::{App, Connection, Message};
use crate::store::Chat;

const WIDTH: f32 = 320.0;
const AVATAR_SIZE: f32 = 42.0;
const LONGEST_PREVIEW: usize = 80;

pub fn view(app: &App) -> Element<'_, Message> {
    let state = match app.connection {
        Connection::Connecting => "connecting",
        Connection::Syncing => "loading chats",
        Connection::Online => "online",
        Connection::Offline => "offline",
    };

    let title = row![
        text("Chats").size(20).width(Fill),
        text(state).size(13).color(style::MUTED),
    ]
    .align_y(Center);

    let search = text_input("Search chats", &app.search)
        .on_input(Message::Search)
        .padding(10)
        .size(14)
        .style(style::search);

    let header = column![title, search].spacing(12).padding(16);
    let content = column![header, chat_list(app)];

    container(content)
        .width(WIDTH)
        .height(Fill)
        .style(style::sidebar)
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

        return center(text(reason).size(14).color(style::MUTED)).into();
    }

    scrollable(list).height(Fill).into()
}

fn chat_row(chat: &Chat, is_open: bool) -> Element<'_, Message> {
    let initial = chat
        .name
        .chars()
        .find(|letter| letter.is_alphanumeric())
        .unwrap_or('#')
        .to_uppercase()
        .to_string();

    let avatar = container(text(initial).size(18))
        .center(AVATAR_SIZE)
        .style(style::avatar(&chat.name));

    let name = text(&chat.name)
        .size(15)
        .width(Fill)
        .wrapping(text::Wrapping::None);
    let time = text(short_time(chat.last_at)).size(12).color(style::MUTED);

    let last_message = text(preview(chat))
        .size(13)
        .color(style::MUTED)
        .width(Fill)
        .wrapping(text::Wrapping::None);

    let mut second_line = row![container(last_message).clip(true)]
        .spacing(8)
        .align_y(Center);

    if chat.unread > 0 {
        let count = text(chat.unread.to_string()).size(11);
        let badge = container(count).padding([2, 7]).style(style::badge);

        second_line = second_line.push(badge);
    }

    let first_line = row![container(name).clip(true), time]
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
    let first_line = chat.last_text.lines().next().unwrap_or_default();
    let line = if first_line.is_empty() {
        "[photo]"
    } else {
        first_line
    };

    let short_line: String = line.chars().take(LONGEST_PREVIEW).collect();

    if chat.last_from_me {
        return format!("You: {short_line}");
    }

    short_line
}

/// Clock time for today, a date for anything older.
fn short_time(seconds: i64) -> String {
    let Some(time) = local_time(seconds) else {
        return String::new();
    };

    let is_today = time.date_naive() == Local::now().date_naive();
    let format = if is_today { "%H:%M" } else { "%d/%m/%y" };

    time.format(format).to_string()
}

pub fn local_time(seconds: i64) -> Option<DateTime<Local>> {
    Local.timestamp_opt(seconds, 0).single()
}
