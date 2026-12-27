use iced::widget::{row, text};
use iced::{Center, Element};

use super::TIME_SIZE;
use super::super::click::on_press;
use super::super::icon::{Icon, icon};
use super::super::over::over;
use super::super::style::{self, Pick};
use super::super::time;
use crate::app::{Menu, Message, open_menu};
use crate::store::{self, Kind, Status};

const MARK_SIZE: f32 = 12.0;

// the time, with everything that stands next to it
pub fn footer(message: &store::Message, pick: Pick) -> Element<'_, Message> {
    let mut line = row![].spacing(3).align_y(Center);

    if message.is_pinned {
        line = line.push(icon(Icon::Pin, MARK_SIZE, pick));
    }

    if message.is_starred {
        line = line.push(icon(Icon::Star, MARK_SIZE, pick));
    }

    let label = text(time_label(message))
        .size(TIME_SIZE)
        .style(style::ink(pick));

    line = line.push(label);

    // nobody reads a call
    if message.from_me && message.kind != Kind::Call {
        line = line.push(mark(message, pick));
    }

    line.into()
}

// one that was not sent offers what can be done about it
fn mark(message: &store::Message, pick: Pick) -> Element<'_, Message> {
    let ticks = ticks(message.status, pick);

    if message.status != Status::Failed {
        return ticks;
    }

    over(
        ticks,
        on_press(open_menu(Menu::Failed(message.id.clone()))),
    )
    .into()
}

// as wide as the footer. blanks at the end of a text would be ignored,
// so the icons are held open by letters
pub fn reserve_room(message: &store::Message) -> String {
    let star = if message.is_starred { "mm" } else { "" };
    let pin = if message.is_pinned { "mm" } else { "" };
    let ticks = if message.from_me { "mm" } else { "" };
    let label = time_label(message).replace(' ', "\u{a0}");

    format!("{pin}{star}{label}{ticks}")
}

fn time_label(message: &store::Message) -> String {
    let clock = time::clock(message.sent_at);

    if message.is_edited {
        return format!("Edited {clock}");
    }

    clock
}

pub fn ticks(status: Status, pick: Pick) -> Element<'static, Message> {
    let (shape, pick): (Icon, Pick) = match status {
        Status::Failed => (Icon::Failed, |colors| colors.danger),
        Status::Sending => (Icon::Clock, pick),
        Status::Sent => (Icon::Tick, pick),
        Status::Delivered => (Icon::Ticks, pick),
        Status::Read => (Icon::Ticks, |colors| colors.read),
    };

    shape.draw(16.0, 11.0, pick).into()
}
