use iced::widget::image::Handle;
use iced::widget::{center, container, image, mouse_area, opaque};
use iced::{Element, Vector};

use super::dialog::{self, Choice};
use super::spinner::spinner;
use super::{calls, chat_menu, emoji_picker, forward, message_menu, popup, start, style, timer_choice};
use crate::app::{Anchor, App, DeletionMessage, Dialog, Layer, Menu, Message, MessageAction};

// none when the message it belongs to is gone
pub fn view<'a>(app: &'a App, layer: &'a Layer) -> Option<Element<'a, Message>> {
    match layer {
        Layer::Menu { menu, at } => {
            let (content, lead) = menu_content(app, menu, *at)?;

            Some(popup::view(content, *at, lead, app.appearance.scale, format!("{menu:?}")))
        }
        Layer::Dialog(dialog) => Some(dialog::view(dialog_content(app, dialog))),
        Layer::Picture(picture) => Some(large_picture(picture.as_ref())),
    }
}

// a click anywhere closes it
fn large_picture(picture: Option<&Handle>) -> Element<'_, Message> {
    let content: Element<'_, Message> = match picture {
        Some(picture) => image(picture).into(),
        None => spinner(40.0, style::photo_text).into(),
    };
    let around = container(center(content)).padding(32).style(style::dimmed);

    opaque(mouse_area(around).on_press(Message::CloseLayer))
}

fn menu_content<'a>(app: &'a App, menu: &'a Menu, at: Anchor) -> Option<(Element<'a, Message>, Vector)> {
    let content = match menu {
        Menu::Chats => chat_menu::all_chats(),
        Menu::Chat(id) => chat_menu::row(app, id)?,
        Menu::OpenChat(id) => chat_menu::open_chat(app, id),
        Menu::MuteTime(id) => chat_menu::mute_times(id),
        Menu::Member(id) => {
            let group = app.open_chat.as_ref()?.group.as_ref()?;

            chat_menu::member(app.member(id)?, group.i_am_admin)
        }
        Menu::Message(id) => return Some(message_menu::view(app, app.message(id)?, at)),
        Menu::React(_) | Menu::Emojis => emoji_picker::view(app),
        Menu::PinTime(id) => message_menu::pin_times(id),
        Menu::Calls => calls::menu(),
        Menu::Call(id) => calls::row_menu(app, id)?,
        Menu::Number(digits) => message_menu::number(digits),
        Menu::Failed(id) => message_menu::unsent(app.message(id)?),
        Menu::Reactors { id, reactors } => message_menu::reactors(app, id, reactors),
    };

    Some((content, Vector::ZERO))
}

fn dialog_content<'a>(app: &'a App, dialog: &'a Dialog) -> Element<'a, Message> {
    match dialog {
        Dialog::Delete(ids) => delete_question(app, ids),
        Dialog::ReportMessage(id) => report_question(id),
        Dialog::Chat { id, action } => chat_menu::chat_question(app, id, *action),
        Dialog::Timer { id, current } => timer_choice::view(id, *current),
        Dialog::RemoveMember(member) => chat_menu::remove_question(member),
        Dialog::DeleteChats(ids) => chat_menu::delete_question(ids),
        Dialog::DeleteCalls(ids) => calls::delete_question(ids),
        Dialog::ClearCalls => calls::clear_question(),
        Dialog::LogOut => chat_menu::log_out_question(),
        Dialog::Forward(forward) => forward::view(app, forward),
        Dialog::NewCall(chosen) => calls::new_call_dialog(app, chosen),
        Dialog::SendDocument(wanted) => start::document_dialog(app, wanted),
    }
}

fn delete_question<'a>(app: &App, ids: &[String]) -> Element<'a, Message> {
    let words = match ids.len() {
        1 => String::from("Delete message?"),
        count => format!("Delete {count} messages?"),
    };
    let mut choices = Vec::new();

    if app.can_delete_for_everyone(ids) {
        choices.push(Choice {
            label: "Delete for everyone",
            message: Message::Delete(DeletionMessage::ForEveryone(ids.to_vec())),
            is_dangerous: true,
        });
    }

    choices.push(Choice {
        label: "Delete for me",
        message: Message::Delete(DeletionMessage::ForMe(ids.to_vec())),
        is_dangerous: true,
    });

    dialog::question(
        words,
        "Deleting for me takes it away from this app and your phone only.",
        choices,
    )
}

fn report_question<'a>(id: &str) -> Element<'a, Message> {
    let report = Choice {
        label: "Report",
        message: Message::Act(String::from(id), MessageAction::Report),
        is_dangerous: true,
    };

    dialog::question(
        String::from("Report this message to WhatsApp?"),
        "The message is sent to WhatsApp. The person who wrote it will not be told.",
        vec![report],
    )
}
