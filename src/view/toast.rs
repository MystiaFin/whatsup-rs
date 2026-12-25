use iced::widget::{button, container, row, text};
use iced::{Center, Element, Fill};

use super::style;
use crate::app::{DeletionMessage, Message, Toast};

const WIDEST: f32 = 420.0;

pub fn view(toast: &Toast) -> Element<'_, Message> {
    let mut line = row![text(&toast.text).size(14)]
        .spacing(18)
        .align_y(Center);

    if toast.has_undo {
        let undo = button(text("Undo").size(14).font(style::MEDIUM))
            .padding(0)
            .style(style::toast_button)
            .on_press(Message::Delete(DeletionMessage::Undo));

        line = line.push(undo);
    }

    let words = container(line)
        .max_width(WIDEST)
        .padding([12, 18])
        .style(style::toast);

    container(words)
        .width(Fill)
        .align_bottom(Fill)
        .padding(24)
        .into()
}
