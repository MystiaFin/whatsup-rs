use iced::widget::{Column, Row, Space, button, column, container, image, row, sensor, text};
use iced::{Bottom, Center, Element, Fill, Padding};

use super::super::ellipsis::ellipsis;
use super::super::file::file_details;
use super::super::icon::{Icon, icon};
use super::super::over::over;
use super::super::photo::length_label;
use super::super::{page, style, time};
use super::sections::{EDGE, SIDE};
use crate::app::{Info, InfoMessage, Message, SharedPage, TILE, site_of, split_links, title};
use crate::store::{self, Collection, Kind};
use crate::whatsapp::MessagePlace;

const TABS: [(&str, Collection); 3] = [
    ("Media", Collection::Media),
    ("Docs", Collection::Documents),
    ("Links", Collection::Links),
];
const LINE_HEIGHT: f32 = 68.0;
const SIGN: f32 = 44.0;
// of the height of the tile
const FADE_PART: f32 = 0.55;
// between two tiles
pub const GAP: f32 = 6.0;

pub fn view<'a>(info: &'a Info, page: &'a SharedPage) -> Element<'a, Message> {
    let back = Message::Info(InfoMessage::LeavePage);
    let content = if page.messages.is_empty() {
        page::quiet_words(match page.tab {
            Collection::Links => "No links",
            Collection::Documents => "No documents",
            _ => "No media",
        })
    } else {
        match page.tab {
            Collection::Links => lines(page, link_line),
            Collection::Documents => lines(page, document_line),
            _ => months(info, page),
        }
    };

    // its key is another one each time there is more
    let end = page.has_more().then(|| {
        sensor(Space::new().width(Fill).height(1))
            .key(page.messages.len())
            .on_show(|_size| Message::Info(InfoMessage::ShowMore))
    });
    let content = container(column![content].push(end))
        .padding(Padding::from([0.0, SIDE]).top(8).bottom(16));

    column![page::led_back_by("", back), tabs(page.tab), page::scrolled(content)]
        .push((!page.is_everywhere).then(everywhere_button))
        .height(Fill)
    .into()
}

// it stays below the page
fn everywhere_button<'a>() -> Element<'a, Message> {
    let words = text("View media from all chats").size(14).font(style::MEDIUM);
    let line = row![icon(Icon::Photos, 20.0, |colors| colors.accent), words]
        .spacing(10)
        .align_y(Center);
    let button = button(line)
        .padding([8, 14])
        .style(style::plain_button)
        .on_press(Message::Info(InfoMessage::ShowEverywhere));

    column![
        container(Space::new().width(Fill).height(1)).style(style::fill(|colors| colors.list_line)),
        container(button).center_x(Fill).padding([8, 0])
    ]
    .into()
}

fn tabs<'a>(open: Collection) -> Element<'a, Message> {
    let mut line = Row::new();

    for (label, tab) in TABS {
        let is_open = tab == open;
        let label = container(text(label).size(14).font(style::MEDIUM)).center(Fill);
        let mark = container(Space::new().width(Fill).height(3)).style(style::fill(if is_open {
            |colors| colors.accent
        } else {
            |colors| colors.surface
        }));
        let show = Message::Info(InfoMessage::ShowShared(tab));
        let button = button(column![label, mark])
            .width(Fill)
            .height(44)
            .padding(0)
            .style(style::tab(is_open))
            .on_press(show);

        line = line.push(button);
    }

    line.into()
}

fn months<'a>(info: &'a Info, page: &'a SharedPage) -> Element<'a, Message> {
    let today = time::today();
    let mut months: Vec<(String, Vec<Element<'a, Message>>)> = Vec::new();

    for message in &page.messages {
        let month = time::month_label(time::day_of(message.sent_at), today);
        let tile = tile(info, message, TILE.width);

        match months.last_mut() {
            Some((last, tiles)) if *last == month => tiles.push(tile),
            _ => months.push((month, vec![tile])),
        }
    }

    let mut parts = Column::new();

    for (month, tiles) in months {
        let tiles = Row::with_children(tiles).spacing(GAP).wrap().vertical_spacing(GAP);

        parts = parts
            .push(super::sections::heading(month))
            .push(container(tiles).padding([0.0, EDGE]));
    }

    parts.into()
}

// a photo or the first picture of a video
pub fn tile<'a>(info: &'a Info, message: &'a store::Message, size: f32) -> Element<'a, Message> {
    let picture: Element<'a, Message> = match info.tiles.get(&message.id) {
        Some(Some(tile)) => image(tile).width(size).height(size).into(),
        _ => container(Space::new().width(size).height(size))
            .style(style::photo_box)
            .into(),
    };
    let is_video = matches!(message.kind, Kind::Video | Kind::Gif | Kind::VideoNote);
    let picture = if is_video {
        over(picture, container(video_line(message, size * FADE_PART)).align_bottom(Fill)).into()
    } else {
        picture
    };
    let place = place_of(message);
    let show = InfoMessage::ShowTile(place.clone());
    let picture = button(picture)
        .padding(0)
        .style(style::bare_button)
        .on_press(Message::Info(InfoMessage::OpenShared(place)));

    sensor(picture)
        .key(message.id.clone())
        .on_show(move |_size| Message::Info(show.clone()))
        .into()
}

// a camera and the length, dark behind them
fn video_line<'a>(message: &store::Message, fade_height: f32) -> Element<'a, Message> {
    let length = message.facts.seconds.map(|seconds| text(length_label(seconds)).size(12));
    let line = row![icon(Icon::VideoFilled, 16.0, style::photo_text)]
        .push(length)
        .spacing(4)
        .align_y(Center);

    container(line)
        .width(Fill)
        .height(fade_height)
        .padding([4, 6])
        .align_y(Bottom)
        .style(style::tile_fade)
        .into()
}

fn place_of(message: &store::Message) -> MessagePlace {
    MessagePlace {
        chat: message.chat.clone(),
        id: message.id.clone(),
    }
}

fn lines<'a>(
    page: &'a SharedPage,
    line: fn(&'a store::Message) -> Element<'a, Message>,
) -> Element<'a, Message> {
    Column::with_children(page.messages.iter().map(line)).into()
}

fn link_line(message: &store::Message) -> Element<'_, Message> {
    let link = split_links(&message.text)
        .into_iter()
        .find_map(|part| Some((part.text, part.address?)));

    // something with :// in it that is not a web address
    let Some((words, address)) = link else {
        return Space::new().into();
    };

    let name = message.card.as_ref().map_or(words, |card| &card.title);
    let site = site_of(&address);

    line(Icon::Link, name, site, message, Message::OpenLink(address))
}

fn document_line(message: &store::Message) -> Element<'_, Message> {
    let open = Message::Info(InfoMessage::OpenShared(place_of(message)));

    line(Icon::Document, title(message), file_details(&message.facts), message, open)
}

fn line<'a>(
    shape: Icon,
    name: &'a str,
    details: String,
    message: &store::Message,
    on_press: Message,
) -> Element<'a, Message> {
    let sign = container(icon(shape, 24.0, |colors| colors.secondary))
        .center(SIGN)
        .style(style::quote_box);
    let date = text(time::list_label(message.sent_at))
        .size(12)
        .style(style::ink(|colors| colors.secondary));
    let words = column![
        ellipsis(name, 14.5, |colors| colors.text),
        ellipsis(details, 12.5, |colors| colors.secondary)
    ]
    .spacing(2);
    let content = row![sign, words, date].spacing(12).align_y(Center);

    button(container(content).center_y(Fill))
        .width(Fill)
        .height(LINE_HEIGHT)
        .padding([0.0, EDGE])
        .style(style::menu_entry)
        .on_press(on_press)
        .into()
}
