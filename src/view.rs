mod animation;
mod avatar;
mod bubble;
mod conversation;
mod ellipsis;
mod icon;
mod login;
mod nav;
#[cfg(test)]
mod preview;
mod sidebar;
mod sticker;
pub mod style;
mod time;
mod wallpaper;

use iced::widget::{Space, button, column, container, row, text};
use iced::{Center, Element, Fill};

use crate::app::{App, Message, Screen};
use style::Pick;

pub fn view(app: &App) -> Element<'_, Message> {
    let screen = match &app.screen {
        Screen::Waiting => login::waiting(),
        Screen::QrCode(data) => login::qr(data),
        Screen::Stopped(reason) => login::stopped(reason),
        Screen::Chats => row![
            nav::view(app),
            vertical_line(|colors| colors.rail_line),
            sidebar::view(app),
            vertical_line(|colors| colors.list_line),
            conversation::view(app)
        ]
        .into(),
    };

    let mut layout = column![container(screen).height(Fill)];

    if let Some(message) = &app.notice {
        layout = layout.push(notice(message));
    }

    layout.into()
}

fn vertical_line(pick: Pick) -> Element<'static, Message> {
    container(Space::new().width(1).height(Fill))
        .style(style::fill(pick))
        .into()
}

fn notice(message: &str) -> Element<'_, Message> {
    let dismiss = button(text("Dismiss").size(13))
        .style(style::plain_button)
        .on_press(Message::DismissNotice);

    let line = row![text(message).size(13).width(Fill), dismiss]
        .spacing(12)
        .align_y(Center);

    container(line)
        .padding([6, 16])
        .width(Fill)
        .style(style::fill(|colors| colors.rail))
        .into()
}
