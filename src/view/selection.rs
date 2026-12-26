use iced::widget::{Space, button, checkbox, container, row, text};
use iced::{Center, Element, Fill};

use super::click::on_press;
use super::hint::hinted_above;
use super::icon::{Icon, icon};
use super::over::over;
use super::style;
use crate::app::{App, Message, SelectionMessage, can_be_answered};
use crate::store;

const BAR_HEIGHT: f32 = 60.0;

// takes every click on the row, so nothing in the message opens by accident
pub fn selectable<'a>(
    message: &store::Message,
    is_selected: bool,
    bubble: Element<'a, Message>,
) -> Element<'a, Message> {
    let mark = checkbox(is_selected).size(18).style(style::check_mark);
    let mark = container(mark).padding([0, 14]);
    let line = row![mark, bubble].align_y(Center);

    let row_id = message.row;
    let toggle = on_press(move |_place| Message::Select(SelectionMessage::Toggle(row_id)));

    over(line, toggle).into()
}

// stands in the place of the field for new messages
pub fn bar(app: &App) -> Element<'_, Message> {
    let selected = app.selected_messages();
    let is_empty = selected.is_empty();
    let can_be_sent = !is_empty && selected.iter().all(|message| can_be_answered(message));

    let stop = bar_button(Icon::Close, "Cancel", SelectionMessage::Stop, true);
    let count = text(format!("{} selected", selected.len())).size(16);

    let line = row![
        stop,
        count,
        Space::new().width(Fill),
        bar_button(Icon::Copy, "Copy", SelectionMessage::Copy, !is_empty),
        bar_button(Icon::StarLine, "Star", SelectionMessage::Star, can_be_sent),
        bar_button(Icon::Delete, "Delete", SelectionMessage::Delete, !is_empty),
        bar_button(Icon::Forward, "Forward", SelectionMessage::Forward, can_be_sent),
    ]
    .spacing(10)
    .align_y(Center);

    container(line)
        .height(BAR_HEIGHT)
        .padding([0, 16])
        .align_y(Center)
        .style(style::fill(|colors| colors.surface))
        .into()
}

fn bar_button<'a>(
    shape: Icon,
    label: &'a str,
    message: SelectionMessage,
    is_active: bool,
) -> Element<'a, Message> {
    let color: style::Pick = if is_active {
        |colors| colors.text
    } else {
        |colors| colors.chip_line
    };

    let button = button(icon(shape, 22.0, color))
        .padding(8)
        .style(style::round_button)
        .on_press_maybe(is_active.then_some(Message::Select(message)));

    hinted_above(button, label)
}
