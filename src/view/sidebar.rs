use iced::widget::{
    Column, button, center, column, container, row, scrollable, text, text_input,
};
use iced::{Center, Element, Fill, Font};

use super::avatar::avatar;
use super::bubble::ticks;
use super::ellipsis::ellipsis;
use super::icon::{Icon, icon};
use super::nav::unread_badge;
use super::{style, time};
use crate::app::{App, Connection, Filter, Message, SEARCH};
use crate::store::{Chat, Kind};
use crate::whatsapp;

const SMALLEST_WIDTH: f32 = 340.0;
const PART_OF_WINDOW: f32 = 0.3;
const HEADER_HEIGHT: f32 = 64.0;
const ROW_HEIGHT: f32 = 72.0;
const AVATAR_SIZE: f32 = 48.0;

pub fn view(app: &App) -> Element<'_, Message> {
    let width = (app.window_width * PART_OF_WINDOW).max(SMALLEST_WIDTH);
    let content = column![header(app), search_field(app), filters(app), chat_list(app)];

    container(content)
        .width(width)
        .height(Fill)
        .style(style::fill(|colors| colors.surface))
        .into()
}

fn header(app: &App) -> Element<'_, Message> {
    let state = match app.connection {
        Connection::Connecting => "connecting",
        Connection::Syncing => "loading chats",
        Connection::Online => "",
        Connection::Offline => "offline",
    };

    let title = text("WhatsApp")
        .size(22)
        .font(style::BOLD)
        .style(style::ink(|colors| colors.title))
        .width(Fill);
    let state = text(state)
        .size(13)
        .style(style::ink(|colors| colors.secondary));

    container(row![title, state].align_y(Center))
        .height(HEADER_HEIGHT)
        .padding([0, 20])
        .align_y(Center)
        .into()
}

fn search_field(app: &App) -> Element<'_, Message> {
    let focus = button(icon(Icon::Search, 18.0, |colors| colors.secondary))
        .padding(8)
        .style(style::round_button)
        .on_press(Message::FocusSearch);

    let input = text_input("Search", &app.search)
        .id(SEARCH)
        .on_input(Message::Search)
        .padding(0)
        .size(15)
        .style(style::search_input);

    let mut line = row![focus, input].spacing(8).align_y(Center);

    if !app.search.is_empty() {
        let clear = button(icon(Icon::Close, 18.0, |colors| colors.secondary))
            .padding(8)
            .style(style::round_button)
            .on_press(Message::Search(String::new()));

        line = line.push(clear);
    }

    let field = container(line)
        .height(40)
        .padding([0, 8])
        .align_y(Center)
        .style(style::search_field);

    container(field).padding([0, 20]).into()
}

fn filters(app: &App) -> Element<'_, Message> {
    let unread = app.chats.iter().filter(|chat| chat.unread > 0);
    let unread_groups = unread.clone().filter(|chat| chat.is_group()).count();

    let chips = row![
        chip(app, Filter::All, "All", 0),
        chip(app, Filter::Unread, "Unread", unread.count()),
        chip(app, Filter::Groups, "Groups", unread_groups),
    ]
    .spacing(8);

    container(chips).padding([10, 20]).into()
}

fn chip<'a>(app: &App, filter: Filter, label: &'a str, count: usize) -> Element<'a, Message> {
    let mut content = row![text(label).size(14).font(style::MEDIUM)]
        .spacing(4)
        .align_y(Center);

    if count > 0 {
        content = content.push(text(count).size(12).font(style::MEDIUM));
    }

    button(container(content).center_y(Fill))
        .height(32)
        .padding([0, 12])
        .style(style::chip(app.filter == filter))
        .on_press(Message::Filter(filter))
        .into()
}

fn chat_list(app: &App) -> Element<'_, Message> {
    let wanted = app.search.trim().to_lowercase();
    let open_id = app.open_chat.as_ref().map(|chat| chat.id.as_str());
    let mut list = Column::new().spacing(4).padding([4, 10]);
    let mut is_empty = true;

    for chat in &app.chats {
        let is_open = open_id == Some(chat.id.as_str());

        // opening a chat marks it as read, it should not vanish under the mouse
        let is_allowed = app.filter.allows(chat) || (is_open && app.filter == Filter::Unread);

        if !is_allowed || !chat.name.to_lowercase().contains(&wanted) {
            continue;
        }

        is_empty = false;
        list = list.push(chat_row(app, chat, is_open));
    }

    if is_empty {
        let reason = match app.filter {
            _ if app.chats.is_empty() => "No chats yet",
            _ if !wanted.is_empty() => "No chat with that name",
            Filter::Unread => "No unread chats",
            Filter::Groups => "No groups",
            Filter::All => "No chats yet",
        };

        let reason = text(reason)
            .size(14)
            .style(style::ink(|colors| colors.secondary));

        return center(reason).into();
    }

    scrollable(list)
        .direction(style::thin_scrollbar())
        .height(Fill)
        .style(style::scrollbar)
        .into()
}

fn chat_row<'a>(app: &'a App, chat: &'a Chat, is_open: bool) -> Element<'a, Message> {
    let is_unread = chat.unread > 0;

    let (time_color, time_font): (style::Pick, Font) = if is_unread {
        (|colors| colors.accent, style::MEDIUM)
    } else {
        (|colors| colors.secondary, style::FONT)
    };
    let time = text(time::list_label(chat.last_at))
        .size(12)
        .font(time_font)
        .style(style::ink(time_color));

    let name = ellipsis(chat.name.as_str(), 16.0, |colors| colors.text);
    let first_line = row![name, time].spacing(8).align_y(Center);

    let mut second_line = row![last_message(chat)]
        .spacing(6)
        .height(20)
        .align_y(Center);

    if chat.muted_until > chrono::Utc::now().timestamp() {
        second_line = second_line.push(icon(Icon::Muted, 18.0, |colors| colors.secondary));
    }

    if is_unread {
        second_line = second_line.push(unread_badge(chat.unread as usize));
    }

    let lines = column![first_line, second_line].spacing(3);
    let content = row![avatar(app, &chat.id, &chat.name, AVATAR_SIZE), lines]
        .spacing(14)
        .align_y(Center);

    button(container(content).center_y(Fill))
        .width(Fill)
        .height(ROW_HEIGHT)
        .padding([0, 12])
        .style(style::chat_row(is_open))
        .on_press_with(|| Message::OpenChat(chat.id.clone()))
        .into()
}

fn last_message(chat: &Chat) -> Element<'_, Message> {
    let is_deleted = chat.last_is_deleted();
    let preview = whatsapp::preview(&chat.last_text, chat.last_kind);

    let shape = match chat.last_kind {
        Kind::Photo => Some(Icon::Photo),
        Kind::Sticker | Kind::LottieSticker => Some(Icon::Sticker),
        Kind::Text if is_deleted => Some(Icon::Blocked),
        Kind::Text => None,
    };

    let mut line = row![].spacing(3).width(Fill).align_y(Center);
    let sender =
        (chat.is_group() && !chat.last_from_me).then(|| format!("{}:", chat.last_sender));

    if chat.last_from_me && !is_deleted {
        line = line.push(ticks(chat.last_status, |colors| colors.secondary));
    }

    // without an icon in between, the name is part of the text
    let words = match (&sender, shape) {
        (Some(sender), None) => format!("{sender} {preview}"),
        _ => preview.to_string(),
    };

    if let Some(shape) = shape {
        if let Some(sender) = sender {
            line = line.push(ellipsis(sender, 14.0, |colors| colors.secondary).shrink());
        }

        line = line.push(icon(shape, 18.0, |colors| colors.secondary));
    }

    let font = if is_deleted {
        style::ITALIC
    } else {
        style::FONT
    };

    line.push(ellipsis(words, 14.0, |colors| colors.secondary).font(font))
        .into()
}
