use iced::widget::{Column, Space, button, container, row};
use iced::{Center, Element, Fill};

use super::ellipsis::ellipsis;
use super::icon::{Icon, icon};
use super::style;
use crate::app::{ChatMessage, Message, OpenChat};
use crate::whatsapp;

const HEIGHT: f32 = 44.0;

// below the header. each click goes to a pinned message and shows the next one
pub fn bar(chat: &OpenChat) -> Option<Element<'_, Message>> {
    let shown_place = chat.shown_pin.checked_rem(chat.pinned.len())?;
    let pinned = &chat.pinned[shown_place];
    let words = whatsapp::preview(&pinned.text, pinned.kind);

    let mut line = row![].spacing(12).align_y(Center);

    if chat.pinned.len() > 1 {
        line = line.push(marks(chat.pinned.len(), shown_place));
    }

    let line = line
        .push(icon(Icon::Pin, 18.0, |colors| colors.secondary))
        .push(ellipsis(words, 14.2, |colors| colors.text));

    let bar = button(container(line).center_y(Fill))
        .width(Fill)
        .height(HEIGHT)
        .padding([0, 20])
        .style(style::pinned_bar)
        .on_press(Message::Chat(ChatMessage::ShowPinned));

    Some(bar.into())
}

// one short line for each pinned message
fn marks<'a>(count: usize, shown_place: usize) -> Element<'a, Message> {
    let mut marks = Column::new().spacing(2);

    for place in 0..count {
        let color: style::Pick = if place == shown_place {
            |colors| colors.accent
        } else {
            |colors| colors.chip_line
        };
        let height = 24.0 / count as f32;
        let mark = container(Space::new().width(3).height(height)).style(style::fill(color));

        marks = marks.push(mark);
    }

    marks.into()
}
