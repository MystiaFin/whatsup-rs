use iced::widget::{Space, button, container};
use iced::{Center, Element, Fill, padding};

use super::super::click::on_right_press;
use super::super::hover::on_row_hover;
use super::super::icon::{Icon, icon};
use super::super::over::over;
use super::super::style;
use crate::app::{Menu, Message, MessageAction, bubble_id, can_be_answered, open_menu_to};
use crate::store;

const BUTTON_SIZE: f32 = 30.0;
// the button and a little air
const SIDE_WIDTH: f32 = 40.0;

// a right click opens the menu of a message. the name leads the bar of buttons to it
pub fn with_menu<'a>(
    bubble: Element<'a, Message>,
    message: &store::Message,
) -> Element<'a, Message> {
    let menu = Menu::Message(message.id.clone());
    let bubble = over(bubble, on_right_press(open_menu_to(menu, message.from_me)));

    container(bubble).id(bubble_id(&message.id)).into()
}

// what stands next to a bubble while the pointer is in the row
pub fn beside<'a>(message: &store::Message) -> Element<'a, Message> {
    if !can_be_answered(message) || !message.kind.has_file() {
        return Space::new().width(SIDE_WIDTH).into();
    }

    let shape = container(icon(Icon::Forward, 20.0, |colors| colors.secondary)).center(BUTTON_SIZE);
    let forward = button(shape)
        .padding(0)
        .style(style::round_button)
        .on_press(Message::Act(message.id.clone(), MessageAction::Forward));

    let forward = container(forward)
        .width(SIDE_WIDTH)
        .height(Fill)
        .padding(padding::horizontal(4))
        .align_y(Center);

    // close to the bubble on both sides
    let forward = if message.from_me {
        forward.align_right(SIDE_WIDTH)
    } else {
        forward
    };

    on_row_hover(forward).into()
}
