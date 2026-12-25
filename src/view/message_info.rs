use iced::widget::{Column, button, column, container, row, scrollable, text};
use iced::{Center, Element, Fill};

use super::avatar::avatar;
use super::ellipsis::ellipsis;
use super::icon::{Icon, icon};
use super::{bubble, search, style, time};
use crate::app::{App, Message};
use crate::store::{Receiver, Status};

const HEADER_HEIGHT: f32 = 64.0;
const AVATAR_SIZE: f32 = 40.0;

// who got one of my messages, and when
pub fn panel<'a>(app: &'a App, receivers: &'a [Receiver], is_group: bool) -> Element<'a, Message> {
    let close = button(icon(Icon::Close, 24.0, |colors| colors.text))
        .padding(8)
        .style(style::round_button)
        .on_press(Message::HidePanel);
    let title = text("Message info").size(16).font(style::MEDIUM);

    let header = container(row![close, title].spacing(12).align_y(Center))
        .height(HEADER_HEIGHT)
        .padding([0, 12])
        .align_y(Center);

    let content = if receivers.is_empty() {
        search::hint("Nobody has received this message yet")
    } else if is_group {
        group_lists(app, receivers)
    } else {
        times_of(&receivers[0])
    };

    column![header, content].height(Fill).into()
}

// one person, so only the times matter
fn times_of<'a>(receiver: &Receiver) -> Element<'a, Message> {
    let seen = receiver.seen;

    column![
        time_row("Played", Status::Read, seen.played_at),
        time_row("Read", Status::Read, seen.read_at),
        time_row("Delivered", Status::Delivered, seen.delivered_at),
    ]
    .spacing(18)
    .padding([10, 24])
    .into()
}

fn time_row<'a>(
    label: &'a str,
    status: Status,
    // unix seconds, none when it did not happen
    at: Option<i64>,
) -> Option<Element<'a, Message>> {
    let at = text(time::full_label(at?))
        .size(13)
        .style(style::ink(|colors| colors.secondary));
    let label = row![
        bubble::ticks(status, |colors| colors.secondary),
        text(label).size(15)
    ]
    .spacing(8)
    .align_y(Center);

    Some(column![label, at].spacing(4).into())
}

fn group_lists<'a>(app: &'a App, receivers: &'a [Receiver]) -> Element<'a, Message> {
    let (readers, others): (Vec<_>, Vec<_>) = receivers
        .iter()
        .partition(|receiver| receiver.seen.read_at.is_some());

    let mut lists = Column::new().spacing(4).padding([4, 10]);

    if !readers.is_empty() {
        lists = lists.push(section("Read by"));
    }

    for reader in readers {
        let read_at = reader.seen.read_at;

        lists = lists.push(person_row(app, reader, read_at));
    }

    if !others.is_empty() {
        lists = lists.push(section("Delivered to"));
    }

    for other in others {
        let delivered_at = other.seen.delivered_at;

        lists = lists.push(person_row(app, other, delivered_at));
    }

    scrollable(lists)
        .direction(style::scrollbar_of(6.0))
        .height(Fill)
        .style(style::hidden_scrollbar)
        .into()
}

fn section<'a>(label: &'a str) -> Element<'a, Message> {
    let label = text(label)
        .size(14)
        .style(style::ink(|colors| colors.accent));

    container(label).padding([8, 12]).into()
}

fn person_row<'a>(app: &'a App, person: &'a Receiver, at: Option<i64>) -> Element<'a, Message> {
    let at = text(at.map(time::full_label).unwrap_or_default())
        .size(13)
        .style(style::ink(|colors| colors.secondary));
    let picture = avatar(app, &person.id, &person.name, AVATAR_SIZE);
    let name = ellipsis(person.name.as_str(), 15.0, |colors| colors.text);

    let line = row![picture, column![name, at].spacing(3)]
        .spacing(14)
        .align_y(Center);

    container(line).padding([6, 12]).into()
}
