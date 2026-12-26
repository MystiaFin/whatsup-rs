use iced::widget::{Column, Row, Space, button, column, container, image, row, sensor, text};
use iced::{Center, Element, Fill, Padding};

use super::super::ellipsis::ellipsis;
use super::super::file::file_details;
use super::super::icon::{Icon, icon};
use super::super::{page, style, time};
use super::sections::{EDGE, SIDE};
use crate::app::{Info, InfoMessage, Message, SharedPage, TILE, site_of, split_links, title};
use crate::store::{self, Collection};

const TABS: [(&str, Collection); 3] = [
    ("Media", Collection::Media),
    ("Links", Collection::Links),
    ("Docs", Collection::Documents),
];
const LINE_HEIGHT: f32 = 68.0;
const SIGN: f32 = 44.0;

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

    column![
        page::led_back_by("Media, links and docs", back),
        tabs(page.tab),
        page::scrolled(content)
    ]
    .height(Fill)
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
        let tile = tile(info, &message.id);

        match months.last_mut() {
            Some((last, tiles)) if *last == month => tiles.push(tile),
            _ => months.push((month, vec![tile])),
        }
    }

    let mut parts = Column::new();

    for (month, tiles) in months {
        let tiles = Row::with_children(tiles).spacing(7).wrap().vertical_spacing(7);

        parts = parts
            .push(super::sections::heading(month))
            .push(container(tiles).padding([0.0, EDGE]));
    }

    parts.into()
}

// a photo or the first picture of a video
pub fn tile<'a>(info: &'a Info, id: &'a str) -> Element<'a, Message> {
    let picture: Element<'a, Message> = match info.tiles.get(id) {
        Some(Some(tile)) => image(tile).width(TILE.width).height(TILE.height).into(),
        _ => container(Space::new().width(TILE.width).height(TILE.height))
            .style(style::photo_box)
            .into(),
    };
    let picture = button(picture)
        .padding(0)
        .style(style::bare_button)
        .on_press(Message::Info(InfoMessage::OpenShared(String::from(id))));

    sensor(picture)
        .key(String::from(id))
        .on_show(move |_size| Message::Info(InfoMessage::ShowTile(String::from(id))))
        .into()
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
    let open = Message::Info(InfoMessage::OpenShared(message.id.clone()));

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
