mod animation;
mod avatar;
mod bubble;
mod conversation;
mod ellipsis;
mod icon;
mod login;
mod nav;
mod over;
mod presence;
#[cfg(test)]
mod preview;
mod search;
mod sidebar;
mod sticker;
pub mod style;
mod time;
pub mod wallpaper;

use iced::widget::{Space, button, column, container, row, text};
use iced::{Center, Element, Fill};

use crate::app::{App, Message, Screen};
use style::Pick;

const SMALLEST_CHAT: f32 = 360.0;

/// The window itself has the colour of a surface. Another fill on top of it is paid for again
/// with every small part that is redrawn.
pub fn view(app: &App) -> Element<'_, Message> {
    let screen = match &app.screen {
        Screen::Waiting => login::waiting(),
        Screen::QrCode(data) => login::qr(data),
        Screen::Stopped(reason) => login::stopped(reason),
        Screen::Chats => chats(app),
    };

    let mut layout = column![container(screen).height(Fill)];

    if let Some(message) = &app.notice {
        layout = layout.push(notice(message));
    }

    layout.into()
}

fn chats(app: &App) -> Element<'_, Message> {
    let screen = row![
        nav::view(app),
        vertical_line(|colors| colors.rail_line),
        sidebar::view(app),
        vertical_line(|colors| colors.list_line),
    ];

    let (Some(chat), Some(search)) = (&app.open_chat, &app.chat_search) else {
        return screen.push(conversation::view(app)).into();
    };

    let panel = container(search::panel(chat, search));

    if search_covers_chat(app) {
        return screen.push(panel.width(Fill)).into();
    }

    screen
        .push(container(conversation::view(app)).width(Fill))
        .push(vertical_line(|colors| colors.list_line))
        .push(panel.width(search::PANEL_WIDTH))
        .into()
}

/// A small window has no room for the search panel next to the chat.
pub fn search_covers_chat(app: &App) -> bool {
    let left = app.window_width - nav::WIDTH - sidebar::width(app);

    left - search::PANEL_WIDTH < SMALLEST_CHAT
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
