use iced::widget::{Column, Space, button, center_x, container, stack, text};
use iced::{Center, Element, Fill};

use super::avatar::avatar;
use super::hint::hinted_beside;
use super::icon::{Icon, icon};
use super::style;
use crate::app::{App, AppearanceMessage, Message, SettingsMessage};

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

    let buttons = Column::new()
        .push(chats_button(app))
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

fn chats_button(app: &App) -> Element<'_, Message> {
    let chats = button(icon(Icon::Chats, 24.0, |colors| colors.text))
        .padding(8)
        .style(style::rail_button)
        .on_press(Message::ShowAllChats);
    let chats = hinted_beside(chats, "Chats");

    let button = container(chats).padding(iced::Padding::ZERO.top(6).left(3).right(3));

    let unread = app.unread_chats();

    if unread == 0 {
        return button.into();
    }

    // sticks out over the corner of the button
    let badge = container(unread_badge(unread))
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
