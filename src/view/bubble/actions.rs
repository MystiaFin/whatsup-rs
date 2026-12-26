use iced::widget::{Space, button, container, row};
use iced::{Center, Element, Fill, padding};

use super::super::click::{on_press, on_press_right, on_right_press};
use super::super::hover::on_row_hover;
use super::super::icon::{Icon, icon};
use super::super::over::over;
use super::super::style;
use crate::app::{Menu, Message, MessageAction, can_be_answered, open_menu, open_menu_to};
use crate::store;

const BUTTON_SIZE: f32 = 30.0;
// two buttons and a little air
const SIDE_WIDTH: f32 = 70.0;

// a right click opens the menu of a message, so does the arrow in its corner
pub fn with_menu<'a>(
    bubble: Element<'a, Message>,
    message: &store::Message,
) -> Element<'a, Message> {
    let menu = Menu::Message(message.id.clone());

    let arrow = icon(Icon::Down, 18.0, style::time_color(message.from_me));
    let arrow = container(arrow)
        .padding([2, 4])
        .style(style::bubble(message.from_me, false));
    let arrow = container(over(arrow, on_press_right(open_menu_to(menu.clone(), message.from_me))))
        .align_right(Fill)
        .height(Fill)
        .padding(3);

    over(
        over(bubble, on_row_hover(arrow)),
        on_right_press(open_menu_to(menu, message.from_me)),
    )
    .into()
}

// the buttons next to a bubble, there while the pointer is in the row
pub fn beside<'a>(message: &store::Message) -> Element<'a, Message> {
    if !can_be_answered(message) {
        return Space::new().width(SIDE_WIDTH).into();
    }

    let mut buttons = row![].align_y(Center);

    if message.kind.has_file() {
        buttons = buttons.push(forward_button(message));
    }

    buttons = buttons.push(react_button(message));

    let buttons = container(buttons)
        .width(SIDE_WIDTH)
        .height(Fill)
        .padding(padding::horizontal(4))
        .align_y(Center);

    // close to the bubble on both sides
    let buttons = if message.from_me {
        buttons.align_right(SIDE_WIDTH)
    } else {
        buttons
    };

    on_row_hover(buttons).into()
}

fn react_button<'a>(message: &store::Message) -> Element<'a, Message> {
    let shape = container(icon(Icon::Smile, 20.0, |colors| colors.secondary)).center(BUTTON_SIZE);

    over(
        shape,
        on_press(open_menu(Menu::React(message.id.clone()))),
    )
    .into()
}

fn forward_button<'a>(message: &store::Message) -> Element<'a, Message> {
    let shape = container(icon(Icon::Forward, 20.0, |colors| colors.secondary)).center(BUTTON_SIZE);
    let action = Message::Act(message.id.clone(), MessageAction::Forward);

    button(shape)
        .padding(0)
        .style(style::round_button)
        .on_press(action)
        .into()
}
