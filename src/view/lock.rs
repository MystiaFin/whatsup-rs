use iced::widget::{button, center, column, container, text, text_input};
use iced::{Center, Element, Fill};

use super::icon::{Icon, icon};
use super::style;
use crate::app::{LOCK_FIELD, Lock, LockMessage, Message};

const WIDTH: f32 = 300.0;

// stands in the place of everything else
pub fn view(lock: &Lock) -> Element<'_, Message> {
    let sign = container(icon(Icon::Lock, 34.0, |colors| colors.on_accent))
        .center(72)
        .style(style::badge);
    let field = password_field("Password", &lock.typed, LockMessage::Type, LockMessage::Open)
        .id(LOCK_FIELD);
    let problem = lock.is_wrong.then(|| problem("This password is wrong"));

    let label = if lock.is_checking { "Checking…" } else { "Unlock" };
    let open = button(text(label).size(14).font(style::MEDIUM).width(Fill).center())
        .width(Fill)
        .padding(11)
        .style(style::accent_button)
        .on_press_maybe((!lock.is_checking).then_some(Message::Lock(LockMessage::Open)));
    let forgot = button(text("Forgot password?").size(14).font(style::MEDIUM))
        .padding([8, 14])
        .style(style::plain_button)
        .on_press(Message::AskLogOut);

    let form = column![field].push(problem).push(open).spacing(12).width(WIDTH);
    let content = column![
        sign,
        text("Whatsup is locked").size(24),
        text("Enter your password to see your chats")
            .size(14.5)
            .style(style::ink(|colors| colors.secondary)),
        form,
        forgot
    ]
    .spacing(18)
    .align_x(Center);

    center(content).into()
}

pub fn password_field<'a>(
    hint: &str,
    value: &str,
    on_input: fn(String) -> LockMessage,
    on_submit: LockMessage,
) -> text_input::TextInput<'a, Message> {
    text_input(hint, value)
        .secure(true)
        .on_input(move |text| Message::Lock(on_input(text)))
        .on_submit(Message::Lock(on_submit))
        .size(15)
        .padding([11, 14])
        .style(style::form_input)
}

pub fn problem<'a>(words: &'a str) -> Element<'a, Message> {
    text(words)
        .size(13)
        .style(style::ink(|colors| colors.danger))
        .into()
}
