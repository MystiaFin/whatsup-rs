use iced::widget::{Column, Space, center, column, container, row, text};
use iced::{Element, Fill, Center, Padding};

use super::super::avatar::avatar;
use super::super::bubble::length_in_words;
use super::super::ellipsis::ellipsis;
use super::super::hint::icon_button;
use super::super::icon::{Icon, icon};
use super::super::{page, start, style, time};
use super::call_icon;
use crate::app::{App, CallGroup, CallMessage, CallsMessage, CallsPage, ChatMessage, ContactMessage, Message, PersonFor};
use crate::store::{Call, CallOutcome};

// in the place of a chat while the calls are open
pub fn beside_list<'a>(app: &'a App, page: &'a CallsPage) -> Element<'a, Message> {
    let Some(group) = page.opened_group() else {
        return nothing_opened();
    };

    let title = text("Call info").size(22).width(Fill);
    let close = icon_button(Icon::Close, "Close", Message::Calls(CallsMessage::CloseCall));
    let header = container(row![title, close].align_y(Center))
        .height(super::HEADER_HEIGHT)
        .padding(Padding::ZERO.left(21).right(18))
        .align_y(Center);
    let card = container(card(app, &group)).padding(Padding::from([21, 20]));

    column![header, page::scrolled(card)].width(Fill).into()
}

fn nothing_opened<'a>() -> Element<'a, Message> {
    let actions = row![
        start::action(Icon::AddCall, "New call", Message::Calls(CallsMessage::Choose(PersonFor::Call))),
        start::action(Icon::AddPersonLine, "Add contact", Message::Contact(ContactMessage::New)),
    ]
    .spacing(24);

    container(center(actions)).style(style::fill(|colors| colors.rail)).into()
}

fn card<'a>(app: &'a App, group: &CallGroup<'a>) -> Element<'a, Message> {
    let call = group.calls[0];
    let name = ellipsis(app.shown_name(&call.chat, &call.name), 16.0, |colors| colors.text);
    let action = |shape, label, message| icon_button(shape, label, message);
    let write = action(Icon::Chat, "Message", Message::Chat(ChatMessage::Open(call.chat.clone())));
    let again = app
        .can_call(&call.chat)
        .then(|| action(Icon::Call, "Voice call", Message::Call(CallMessage::Start(call.chat.clone()))));
    let header = row![avatar(app, &call.chat, &call.name, super::AVATAR_SIZE), name, write]
        .push(again)
        .spacing(12)
        .align_y(Center);
    let header = container(header)
        .height(73)
        .padding(Padding::ZERO.left(16).right(12))
        .align_y(Center);

    // the calls of a group are of one day
    let date = text(time::day_label(time::day_of(call.started_at), time::today()))
        .size(14)
        .style(style::ink(|colors| colors.secondary));
    let lines = group.calls.iter().map(|call| call_line(call));
    let lines = Column::with_children(lines).spacing(16);
    let below = column![date, lines]
        .spacing(18)
        .padding(Padding::from([21, 16]).bottom(20));

    container(column![header, line_between(), below])
        .width(Fill)
        .padding(1)
        .style(style::outlined_card)
        .into()
}

fn line_between<'a>() -> Element<'a, Message> {
    container(Space::new().width(Fill).height(1))
        .style(style::fill(|colors| colors.list_line))
        .into()
}

fn call_line(call: &Call) -> Element<'_, Message> {
    let quiet = |words: String| text(words).size(14).style(style::ink(|colors| colors.secondary));
    let first_line = row![text(title(call)).size(14).width(Fill), quiet(details(call))];
    let words = column![first_line, quiet(time::clock(call.started_at))].spacing(2);

    row![icon(call_icon(call), 20.0, |colors| colors.text), words]
        .spacing(12)
        .align_y(Center)
        .into()
}

fn title(call: &Call) -> String {
    let kind = if call.is_video { "video call" } else { "voice call" };

    match call.from_me {
        _ if call.is_missed() => format!("Missed {kind}"),
        Some(true) => format!("Outgoing {kind}"),
        Some(false) => format!("Incoming {kind}"),
        None if call.is_video => String::from("Video call"),
        None => String::from("Voice call"),
    }
}

// empty when nothing more is known
fn details(call: &Call) -> String {
    if call.is_elsewhere {
        return String::from("Answered on another device");
    }

    match (call.outcome, call.seconds.filter(|seconds| *seconds > 0)) {
        (CallOutcome::Answered, Some(seconds)) => length_in_words(seconds),
        (CallOutcome::Missed, _) if call.from_me == Some(true) => String::from("No answer"),
        (CallOutcome::Declined, _) => String::from("Declined"),
        _ => String::new(),
    }
}
