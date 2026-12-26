use iced::widget::{Column, button, checkbox, column, container, row, text};
use iced::{Center, Element, Fill};

use super::{dialog, style};
use crate::app::{ChatAction, Message, TIMERS};

// how long new messages of a chat stay
pub fn view<'a>(id: &str, current: Option<u32>) -> Element<'a, Message> {
    let title = text("Disappearing messages").size(19).font(style::MEDIUM);
    let details = "New messages in this chat disappear for everyone after this time. \
                   Everyone in the chat can see the change.";
    let details = text(details)
        .size(14.2)
        .style(style::ink(|colors| colors.secondary));
    let mut choices = Column::new();

    for (label, seconds) in TIMERS {
        let is_current = current == Some(seconds);
        let mark = checkbox(is_current).size(18).style(style::check_mark);
        let line = row![mark, text(label).size(15)].spacing(14).align_y(Center);
        let choose = Message::ActOnChat(String::from(id), ChatAction::SetTimer(seconds));

        let choice = button(line)
            .width(Fill)
            .padding([10, 12])
            .style(style::menu_entry)
            .on_press(if is_current { Message::CloseLayer } else { choose });

        choices = choices.push(choice);
    }

    let cancel = container(dialog::cancel()).align_right(Fill);

    column![title, details, choices, cancel].spacing(18).into()
}
