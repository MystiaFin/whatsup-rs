use iced::alignment::Horizontal;
use iced::keyboard::{Key, key};
use iced::widget::text_editor::{Binding, KeyPress, Status as EditorStatus};
use iced::widget::{
    Column, button, center, column, container, image, mouse_area, row, scrollable, text,
    text_editor,
};
use iced::{Center, Element, Fill};

use super::sidebar::local_time;
use super::{sticker, style};
use crate::app::{App, COMPOSER, MESSAGE_LIST, Message, OpenChat};
use crate::store::{self, Kind, Status};

const WIDEST_BUBBLE: f32 = 480.0;
const LARGEST_PHOTO: f32 = 320.0;

pub fn view(app: &App) -> Element<'_, Message> {
    let Some(chat) = &app.open_chat else {
        return center(text("Pick a chat").color(style::MUTED)).into();
    };

    let header = container(text(&chat.name).size(17))
        .padding(16)
        .width(Fill)
        .style(style::sidebar);

    column![header, message_list(app, chat), composer(app)].into()
}

fn message_list<'a>(app: &'a App, chat: &'a OpenChat) -> Element<'a, Message> {
    let mut list = Column::new().spacing(6).padding(16).width(Fill);

    if chat.has_older {
        let load_older = button(text("Load older messages").size(13))
            .style(style::plain_button)
            .on_press(Message::LoadOlder);

        list = list.push(container(load_older).center_x(Fill));
    }

    let mut last_day = None;

    for message in &chat.messages {
        let day = local_time(message.sent_at).map(|time| time.date_naive());

        if day != last_day {
            let label = day.map(|day| day.format("%A, %-d %B %Y").to_string());
            let label = text(label.unwrap_or_default()).size(12).color(style::MUTED);

            list = list.push(container(label).center_x(Fill).padding([8, 0]));
            last_day = day;
        }

        list = list.push(message_row(app, message, chat.is_group));
    }

    scrollable(list)
        .id(MESSAGE_LIST)
        .anchor_bottom()
        .width(Fill)
        .height(Fill)
        .into()
}

fn message_row<'a>(
    app: &'a App,
    message: &'a store::Message,
    is_group: bool,
) -> Element<'a, Message> {
    let mut content = Column::new().spacing(4);

    if is_group && !message.from_me {
        content = content.push(text(&message.sender_name).size(13).color(style::ACCENT));
    }

    if message.kind == Kind::Photo {
        content = content.push(photo(message));
    }

    if matches!(message.kind, Kind::Sticker | Kind::LottieSticker) {
        content = content.push(sticker::view(app, message));
    } else if !message.text.is_empty() {
        content = content.push(text(&message.text).size(15));
    }

    content = content.push(text(footer(message)).size(11).color(style::MUTED));

    let bubble = container(content)
        .padding([8, 12])
        .max_width(WIDEST_BUBBLE)
        .style(style::bubble(message.from_me));

    // iced text cannot be selected, right click copies the whole message
    let bubble = mouse_area(bubble).on_right_press(Message::Copy(message.text.clone()));

    let side = if message.from_me {
        Horizontal::Right
    } else {
        Horizontal::Left
    };

    container(bubble).width(Fill).align_x(side).into()
}

fn photo(message: &store::Message) -> Element<'_, Message> {
    let Some(path) = &message.media_path else {
        return button(text("Load photo").size(14))
            .padding(0)
            .style(style::plain_button)
            .on_press_with(|| Message::LoadImage(message.id.clone()))
            .into();
    };

    let picture = container(image(path).border_radius(6))
        .max_width(LARGEST_PHOTO)
        .max_height(LARGEST_PHOTO);

    button(picture)
        .padding(0)
        .style(style::bare_button)
        .on_press_with(|| Message::OpenImage(path.clone()))
        .into()
}

fn footer(message: &store::Message) -> String {
    let time = local_time(message.sent_at)
        .map(|time| time.format("%H:%M").to_string())
        .unwrap_or_default();

    if !message.from_me {
        return time;
    }

    let status = match message.status {
        Status::Failed => "not sent",
        Status::Sending => "sending",
        Status::Sent => "sent",
        Status::Delivered => "delivered",
        Status::Read => "read",
    };

    format!("{time}  {status}")
}

fn composer(app: &App) -> Element<'_, Message> {
    let Some(draft) = app.draft() else {
        return column![].into();
    };

    let online = app.is_online();

    let photo = button(text("Photo").size(14))
        .padding(10)
        .style(style::plain_button)
        .on_press_maybe(online.then_some(Message::PickImage));

    let input = text_editor(draft)
        .id(COMPOSER)
        .placeholder("Write a message")
        .on_action(Message::Edit)
        .key_binding(send_on_enter)
        .padding(10)
        .size(15)
        .min_height(22)
        .max_height(160)
        .style(style::composer);

    let send = button(text("Send").size(14))
        .padding([10, 18])
        .style(style::accent_button)
        .on_press_maybe(online.then_some(Message::Send));

    let line = row![photo, input, send].spacing(8).align_y(Center);

    container(line).padding(12).style(style::sidebar).into()
}

/// Enter sends, shift+enter starts a new line.
fn send_on_enter(press: KeyPress) -> Option<Binding<Message>> {
    let is_focused = matches!(press.status, EditorStatus::Focused { .. });
    let is_enter = press.key == Key::Named(key::Named::Enter);

    if is_focused && is_enter && !press.modifiers.shift() {
        return Some(Binding::Custom(Message::Send));
    }

    Binding::from_key_press(press)
}
