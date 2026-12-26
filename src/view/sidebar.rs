use iced::widget::{Column, Row, Space, button, column, container, row, scrollable, text};
use iced::{Center, Element, Fill, Font, Padding};

use super::avatar::avatar;
use super::bubble::ticks;
use super::click::{on_press, on_press_right, on_right_press};
use super::ellipsis::ellipsis;
use super::hint::{hinted, icon_button};
use super::hover::on_row_hover;
use super::icon::{Icon, icon};
use super::nav::{badge, unread_badge};
use super::over::over;
use super::scroll_area::scroll_area;
use super::{chat_selection, search, style, time};
use crate::app::{
    App, ChatMessage, Connection, Filter, Menu, Message, SEARCH, SearchMessage, open_menu, open_menu_to,
};
use crate::store::{Chat, Kind, LastMessage};
use crate::whatsapp;

const SMALLEST_WIDTH: f32 = 340.0;
const PART_OF_WINDOW: f32 = 0.3;
const HEADER_HEIGHT: f32 = 64.0;
const ROW_HEIGHT: f32 = 72.0;
const ARCHIVE_ROW_HEIGHT: f32 = 48.0;
const UNREAD_DOT: f32 = 12.0;
const AVATAR_SIZE: f32 = 48.0;

pub fn width(app: &App) -> f32 {
    (app.window_width * PART_OF_WINDOW)
        .round()
        .max(SMALLEST_WIDTH)
}

pub fn view(app: &App) -> Element<'_, Message> {
    let field = search::field(
        SEARCH,
        "Search or start a new chat",
        &app.search.text,
        Message::Focus(SEARCH),
        |text| Message::Search(SearchMessage::All(text)),
    );
    let field = container(field).padding([0, 20]);
    let header = if app.chat_selection.is_some() {
        chat_selection::header(app, HEADER_HEIGHT)
    } else if app.filter == Filter::Archived {
        archive_header()
    } else {
        header(app)
    };
    let content = if app.filter == Filter::Archived {
        column![header, chat_list(app)]
    } else {
        column![header, field, filters(app), chat_list(app)]
    };

    container(content)
        .width(width(app))
        .height(Fill)
        .into()
}

fn header(app: &App) -> Element<'_, Message> {
    let percent = app.first_load.as_ref().and_then(|load| load.percent);
    let state = match (app.connection, percent) {
        (Connection::Connecting, _) => String::from("connecting"),
        (Connection::Syncing, Some(percent)) => format!("loading chats, {percent}%"),
        (Connection::Syncing, None) => String::from("loading chats"),
        (Connection::Online, _) => String::new(),
        (Connection::Offline, _) => String::from("offline"),
    };

    let title = text("WhatsApp")
        .size(22)
        .font(style::BOLD)
        .style(style::ink(|colors| colors.title))
        .width(Fill);
    let state = text(state)
        .size(13)
        .style(style::ink(|colors| colors.secondary));

    let menu = container(icon(Icon::Dots, 24.0, |colors| colors.text)).padding(8);
    let menu = over(menu, on_press_right(open_menu_to(Menu::Chats, true)));
    let menu = hinted(menu, "Menu");

    container(row![title, state, menu].align_y(Center))
        .height(HEADER_HEIGHT)
        .padding(Padding::ZERO.left(20).right(12))
        .align_y(Center)
        .into()
}

fn archive_header() -> Element<'static, Message> {
    let back = icon_button(Icon::Back, "Back", Message::ShowAllChats);
    let title = text("Archived")
        .size(16)
        .font(style::MEDIUM)
        .style(style::ink(|colors| colors.text));

    container(row![back, title].spacing(12).align_y(Center))
        .height(HEADER_HEIGHT)
        .padding([0, 14])
        .align_y(Center)
        .into()
}

fn filters(app: &App) -> Element<'_, Message> {
    let unread = app.chats.iter().filter(|chat| Filter::Unread.allows(chat));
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
        content = content.push(text(count).size(12));
    }

    button(container(content).center_y(Fill))
        .height(32)
        .padding([0, 12])
        .style(style::chip(app.filter == filter))
        .on_press(Message::Filter(filter))
        .into()
}

fn chat_list(app: &App) -> Element<'_, Message> {
    let wanted = app.search.text.trim();
    let wanted_name = wanted.to_lowercase();
    let open_id = app.open_chat.as_ref().map(|chat| chat.id.as_str());
    let mut rows = Vec::new();

    for chat in &app.chats {
        let is_open = open_id == Some(chat.id.as_str());

        // opening a chat marks it as read, it should not vanish under the mouse
        let was_just_read = is_open && app.filter == Filter::Unread && !chat.is_archived;
        let is_searched_for = app.filter == Filter::All && !wanted.is_empty();
        let is_allowed = app.filter.allows(chat) || was_just_read || is_searched_for;

        if is_allowed && chat.name.to_lowercase().contains(&wanted_name) {
            rows.push(chat_row(app, chat, is_open));
        }
    }

    let has_archive = app.chats.iter().any(|chat| chat.is_archived);
    let shows_archive = has_archive && app.filter == Filter::All && wanted.is_empty();

    if rows.is_empty() && app.search.hits.is_empty() && !shows_archive {
        return search::hint(match app.filter {
            _ if app.chats.is_empty() && app.first_load.is_some() => "Loading your chats",
            _ if app.chats.is_empty() => "No chats yet",
            // the messages are still being searched
            _ if !wanted.is_empty() && !app.search.is_done => "",
            _ if !wanted.is_empty() => "No chats or messages found",
            Filter::Unread => "No unread chats",
            Filter::Groups => "No groups",
            Filter::Archived => "No archived chats",
            Filter::All => "No chats yet",
        });
    }

    let mut list = Column::new().spacing(4).padding([4, 10]);

    if shows_archive {
        list = list.push(archive_row(app));
    }

    if !wanted.is_empty() && !rows.is_empty() {
        list = list.push(section("Chats"));
    }

    list = list.extend(rows);

    if !app.search.hits.is_empty() {
        list = list.push(section("Messages"));
    }

    for hit in &app.search.hits {
        list = list.push(search::hit_row(app, hit, wanted));
    }

    let list = scrollable(list)
        .direction(style::scrollbar_of(6.0))
        .height(Fill)
        .style(style::hidden_scrollbar);

    scroll_area(list).into()
}

// leads to the archived chats, the number says how many of them are unread
fn archive_row(app: &App) -> Element<'_, Message> {
    let shape = icon(Icon::Archive, 20.0, |colors| colors.secondary);
    let label = text("Archived")
        .size(15)
        .style(style::ink(|colors| colors.secondary))
        .width(Fill);

    let mut line = row![container(shape).center_x(AVATAR_SIZE), label]
        .spacing(16)
        .align_y(Center);

    let unread_count = app
        .chats
        .iter()
        .filter(|chat| chat.is_archived && chat.is_unread())
        .count();

    if unread_count > 0 {
        let count = text(unread_count)
            .size(12)
            .font(style::MEDIUM)
            .style(style::ink(|colors| colors.accent));

        line = line.push(count);
    }

    button(container(line).center_y(Fill))
        .width(Fill)
        .height(ARCHIVE_ROW_HEIGHT)
        .padding([0, 12])
        .style(style::chat_row(false))
        .on_press(Message::Filter(Filter::Archived))
        .into()
}

fn section(label: &str) -> Element<'_, Message> {
    let label = text(label)
        .size(14)
        .font(style::MEDIUM)
        .style(style::ink(|colors| colors.secondary));

    container(label).padding([10, 12]).into()
}

fn chat_row<'a>(app: &'a App, chat: &'a Chat, is_open: bool) -> Element<'a, Message> {
    let is_unread = chat.is_unread();

    let (time_color, time_font): (style::Pick, Font) = if is_unread {
        (|colors| colors.accent, style::MEDIUM)
    } else {
        (|colors| colors.secondary, style::FONT)
    };
    let time = text(time::list_label(chat.last_at))
        .size(12)
        .font(time_font)
        .style(style::ink(time_color));

    let name = ellipsis(app.shown_name(&chat.id, &chat.name), 16.0, |colors| colors.text);
    let first_line = row![name, time].spacing(8).align_y(Center);

    let preview = match (app.activity_words(&chat.id), &chat.last) {
        (Some(words), _) => ellipsis(words, 14.0, |colors| colors.accent).into(),
        (None, Some(last)) => last_message(last, chat.is_group()),
        (None, None) => Space::new().width(Fill).into(),
    };

    let second_line = row![preview, badges(chat)].spacing(6).height(20).align_y(Center);
    let lines = column![first_line, second_line].spacing(3);
    let content = row![avatar(app, &chat.id, &chat.name, AVATAR_SIZE), lines]
        .spacing(16)
        .align_y(Center);

    let line = list_row(content, is_open, Message::Chat(ChatMessage::Open(chat.id.clone())));

    if let Some(selection) = &app.chat_selection {
        return chat_selection::selectable(&chat.id, selection.contains(&chat.id), line);
    }

    with_menu(line, chat)
}

// at the end of the second line
fn badges<'a>(chat: &Chat) -> Row<'a, Message> {
    let mut badges = Row::new().spacing(6).height(20).align_y(Center);

    if chat.muted_until > chrono::Utc::now().timestamp() {
        badges = badges.push(icon(Icon::Muted, 18.0, |colors| colors.secondary));
    }

    if chat.is_pinned {
        badges = badges.push(icon(Icon::Pin, 18.0, |colors| colors.secondary));
    }

    if chat.mentions > 0 {
        badges = badges.push(badge(String::from("@")));
    }

    if chat.unread > 0 {
        badges = badges.push(unread_badge(chat.unread as usize));
    } else if chat.is_marked_unread {
        let dot = container(Space::new().width(UNREAD_DOT).height(UNREAD_DOT));

        badges = badges.push(dot.style(style::badge));
    }

    badges
}

// a right click opens the menu of a chat, so does the arrow in its corner
fn with_menu<'a>(line: Element<'a, Message>, chat: &Chat) -> Element<'a, Message> {
    let menu = Menu::Chat(chat.id.clone());

    let arrow = container(icon(Icon::Down, 20.0, |colors| colors.secondary)).padding([0, 4]);
    let arrow = over(arrow, on_press(open_menu(menu.clone())));
    // the badges make room for the arrow, so they are drawn again further left
    let corner = container(row![badges(chat), arrow].spacing(2))
        .padding(Padding::ZERO.left(4))
        .style(style::row_corner);
    let corner = container(corner)
        .align_right(Fill)
        .align_bottom(Fill)
        .padding(Padding::ZERO.right(8).bottom(13));

    over(over(line, on_row_hover(corner)), on_right_press(open_menu(menu))).into()
}

pub fn list_row<'a>(
    content: impl Into<Element<'a, Message>>,
    is_open: bool,
    on_press: Message,
) -> Element<'a, Message> {
    button(container(content).center_y(Fill))
        .width(Fill)
        .height(ROW_HEIGHT)
        .padding([0, 12])
        .style(style::chat_row(is_open))
        .on_press(on_press)
        .into()
}

fn last_message(last: &LastMessage, is_group: bool) -> Element<'_, Message> {
    let is_deleted = last.is_deleted();
    let preview = whatsapp::preview(&last.text, last.kind);

    let shape = match last.kind {
        Kind::Photo => Some(Icon::Photo),
        Kind::Sticker | Kind::LottieSticker => Some(Icon::Sticker),
        Kind::Video | Kind::Gif | Kind::VideoNote => Some(Icon::Video),
        Kind::Voice => Some(Icon::Microphone),
        Kind::Audio => Some(Icon::Sound),
        Kind::Document => Some(Icon::Document),
        Kind::Text if is_deleted => Some(Icon::Blocked),
        Kind::Text | Kind::Unsupported | Kind::ViewOnce | Kind::Waiting => None,
    };

    let mut line = row![].spacing(3).width(Fill).align_y(Center);
    let sender = (is_group && !last.from_me).then(|| format!("{}:", last.sender_name));

    if last.from_me && !is_deleted {
        line = line.push(ticks(last.status, |colors| colors.secondary));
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

    let is_notice = is_deleted || whatsapp::notice(last.kind).is_some();
    let font = if is_notice {
        style::ITALIC
    } else {
        style::FONT
    };

    line.push(ellipsis(words, 14.0, |colors| colors.secondary).font(font))
        .into()
}
