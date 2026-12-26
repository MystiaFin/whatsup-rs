use iced::widget::{button, center, column, container, mouse_area, opaque, row, text};
use iced::{Center, Element, Fill};

use super::soft_shadow::lifted;
use super::style;
use crate::app::Message;

const WIDTH: f32 = 440.0;

// an answer below a question
pub struct Choice {
    pub label: &'static str,
    pub message: Message,
    pub is_dangerous: bool,
}

// a window in the middle, what lies behind it cannot be used
pub fn view(content: Element<'_, Message>) -> Element<'_, Message> {
    let frame = container(content)
        .width(WIDTH)
        .padding(24)
        .style(style::popup(style::POPUP_RADIUS));

    let outside = mouse_area(center(opaque(lifted(frame, style::POPUP_RADIUS))).padding(16).style(style::dimmed))
        .on_press(Message::CloseLayer);

    opaque(outside)
}

pub fn question<'a>(
    words: String,
    details: &'a str,
    choices: Vec<Choice>,
) -> Element<'a, Message> {
    let details = text(details)
        .size(14.2)
        .style(style::ink(|colors| colors.secondary));
    let words = text(words).size(19).font(style::MEDIUM);

    // short labels fit next to each other, three choices do not
    let answers: Element<'a, Message> = if choices.len() > 1 {
        column(choices.into_iter().map(answer).chain([cancel()]))
            .spacing(10)
            .width(Fill)
            .align_x(iced::Alignment::End)
            .into()
    } else {
        let answers = row([cancel()].into_iter().chain(choices.into_iter().map(answer)))
            .spacing(10)
            .align_y(Center);

        container(answers).align_right(Fill).into()
    };

    column![words, details, answers].spacing(18).into()
}

pub fn cancel<'a>() -> Element<'a, Message> {
    let label = text("Cancel").size(14).font(style::MEDIUM);

    button(label)
        .padding([9, 20])
        .style(style::outlined_button)
        .on_press(Message::CloseLayer)
        .into()
}

fn answer<'a>(choice: Choice) -> Element<'a, Message> {
    let label = text(choice.label).size(14).font(style::MEDIUM);
    let style = if choice.is_dangerous {
        style::danger_button
    } else {
        style::pill_button
    };

    button(label)
        .padding([9, 20])
        .style(style)
        .on_press(choice.message)
        .into()
}
