use iced::widget::{Space, button, container};
use iced::{Center, Element, Fill, padding};

use super::super::click::on_right_press;
use super::super::hover::on_row_hover;
use super::super::icon::{Icon, icon};
use super::super::over::over;
use super::super::style;
use crate::app::{Menu, Message, MessageAction, bubble_id, can_be_answered, open_menu, split_links};
use crate::store::{self, Kind};

const BUTTON_SIZE: f32 = 30.0;
// the button and a little air
const SIDE_WIDTH: f32 = 40.0;

// a right click opens the menu of a message. the name leads the bar of buttons to it
pub fn with_menu<'a>(
    bubble: Element<'a, Message>,
    message: &store::Message,
) -> Element<'a, Message> {
    let menu = Menu::Message(message.id.clone());
    let bubble = over(bubble, on_right_press(open_menu(menu)));

    container(bubble).id(bubble_id(&message.id)).into()
}

// photos, files and links are what people pass on
fn has_forward_button(message: &store::Message) -> bool {
    let has_link = || {
        split_links(&message.text)
            .iter()
            .any(|part| part.address.is_some())
    };

    can_be_answered(message) && (message.kind.has_file() || has_link())
}

// what stands next to a bubble
pub fn beside<'a>(message: &store::Message) -> Element<'a, Message> {
    if !has_forward_button(message) {
        return Space::new().width(SIDE_WIDTH).into();
    }

    let shape = container(icon(Icon::Forward, 20.0, |colors| colors.text)).center(BUTTON_SIZE);
    let forward = button(shape)
        .padding(0)
        .style(style::floating_button)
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

    // these are seldom passed on
    if matches!(message.kind, Kind::Sticker | Kind::LottieSticker | Kind::Voice | Kind::Audio) {
        return on_row_hover(forward).into();
    }

    forward.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::made_up_message;

    #[test]
    fn a_link_can_be_passed_on_with_one_click() {
        let mut message = made_up_message(false, 1);
        assert!(!has_forward_button(&message));

        message.text = String::from("look: example.com");
        assert!(has_forward_button(&message));

        message.kind = Kind::Photo;
        message.text.clear();
        assert!(has_forward_button(&message));
    }
}
