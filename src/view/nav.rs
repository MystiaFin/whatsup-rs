use iced::widget::{Column, Space, button, center_x, container, stack, text};
use iced::{Center, Element, Fill};

use super::avatar::avatar;
use super::hint::hinted_beside;
use super::icon::{Icon, icon};
use super::style;
use crate::app::{App, AppearanceMessage, CallsMessage, Message, SettingsMessage, SidePage};

pub const WIDTH: f32 = 64.0;
const BUTTON_SIZE: f32 = 40.0;

pub fn view(app: &App) -> Element<'_, Message> {
    let theme_icon = if app.is_dark() { Icon::Sun } else { Icon::Moon };
    let switch_theme = button(icon(theme_icon, 24.0, |colors| colors.secondary))
        .padding(8)
        .style(style::round_button)
        .on_press(Message::Appearance(AppearanceMessage::Switch));
    let words = if app.is_dark() { "Light theme" } else { "Dark theme" };
    let switch_theme = hinted_beside(switch_theme, words);

    let own_picture = app
        .own_id
        .as_deref()
        .map(|id| settings_button(avatar(app, id, "You", 28.0)));

    let shows_calls = matches!(app.side, Some(SidePage::Calls(_)));
    let chats = page_button(Icon::Chats, "Chats", !shows_calls, app.unread_chats(), Message::ShowAllChats);
    let open_calls = Message::Calls(CallsMessage::Open);
    let calls = page_button(Icon::Call, "Calls", shows_calls, app.missed_calls as usize, open_calls);

    let buttons = Column::new()
        .push(chats)
        .push(calls)
        .push(Space::new().height(Fill))
        .push(switch_theme)
        .push(own_picture)
        .spacing(8)
        .align_x(Center);

    container(center_x(buttons))
        .width(WIDTH)
        .height(Fill)
        // the badge above the first button takes six more
        .padding(iced::Padding::ZERO.top(4).bottom(12))
        .style(style::fill(|colors| colors.rail))
        .into()
}

fn settings_button(own_picture: Element<'_, Message>) -> Element<'_, Message> {
    let settings = button(own_picture)
        .padding(6)
        .style(style::round_button)
        .on_press(Message::Settings(SettingsMessage::Open));

    hinted_beside(settings, "Settings")
}

fn page_button<'a>(
    shape: Icon,
    label: &'static str,
    is_open: bool,
    count: usize,
    message: Message,
) -> Element<'a, Message> {
    let page = button(icon(shape, 24.0, |colors| colors.text))
        .padding(8)
        .style(style::rail_button(is_open))
        .on_press(message);
    let page = hinted_beside(page, label);

    let button = container(page).padding(iced::Padding::ZERO.top(6).left(3).right(3));

    if count == 0 {
        return button.into();
    }

    // sticks out over the corner of the button
    let badge = container(unread_badge(count))
        .width(BUTTON_SIZE + 6.0)
        .align_right(BUTTON_SIZE + 6.0);

    stack![button, badge].into()
}

pub fn unread_badge(count: usize) -> Element<'static, Message> {
    badge(count.to_string())
}

pub fn badge(label: String) -> Element<'static, Message> {
    let label = text(label).size(12).font(style::MEDIUM);

    container(container(label).center_x(iced::Shrink).padding([2, 7]))
        .style(style::badge)
        .into()
}
