use iced::widget::{Space, checkbox, container, row, text};
use iced::{Center, Element, Fill, Padding};

use super::hint::icon_button;
use super::icon::Icon;
use super::over::over;
use super::click::on_press;
use super::style;
use crate::app::{App, ChatSelectionMessage, Message};

// stands in the place of the title while chats get marks
pub fn header<'a>(app: &App, height: f32) -> Element<'a, Message> {
    let selected = app.selected_chats();
    let stop = Message::SelectChats(ChatSelectionMessage::Stop);
    let count = text(format!("{} selected", selected.len())).size(16).font(style::MEDIUM);

    let mut line = row![icon_button(Icon::Close, "Cancel", stop), count, Space::new().width(Fill)]
        .spacing(4)
        .align_y(Center);

    let act = |shape, label, message| icon_button(shape, label, Message::SelectChats(message));

    if !selected.is_empty() {
        let has_unread = selected.iter().any(|chat| chat.is_unread());
        let has_current = selected.iter().any(|chat| !chat.is_archived);

        line = line.push(if has_unread {
            act(Icon::Read, "Mark as read", ChatSelectionMessage::MarkRead)
        } else {
            act(Icon::Unread, "Mark as unread", ChatSelectionMessage::MarkUnread)
        });
        line = line.push(if has_current {
            act(Icon::Archive, "Archive", ChatSelectionMessage::Archive)
        } else {
            act(Icon::Archive, "Unarchive", ChatSelectionMessage::Unarchive)
        });
    }

    if app.can_delete_selected() {
        line = line.push(act(Icon::Delete, "Delete", ChatSelectionMessage::AskDelete));
    }

    container(line)
        .height(height)
        .padding(Padding::ZERO.left(12).right(12))
        .align_y(Center)
        .into()
}

// takes every click on the row, so no chat opens by accident
pub fn selectable<'a>(id: &str, is_selected: bool, line: Element<'a, Message>) -> Element<'a, Message> {
    let mark = checkbox(is_selected).size(18).style(style::check_mark);
    let mark = container(mark).padding(Padding::ZERO.left(12));
    let line = row![mark, line].align_y(Center);

    let id = String::from(id);
    let toggle = on_press(move |_place| {
        Message::SelectChats(ChatSelectionMessage::Toggle(id.clone()))
    });

    over(line, toggle).into()
}
