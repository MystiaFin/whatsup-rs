use iced::Element;
use iced::widget::{container, image, sensor, text};

use super::icon::Icon;
use super::style;
use crate::app::{App, Avatar, AvatarMessage, Message};

/// A round profile picture, asked for when it is seen for the first time.
pub fn avatar<'a>(app: &App, id: &str, name: &str, size: f32) -> Element<'a, Message> {
    let picture = match app.avatars.get(id) {
        Some(Avatar::Ready(handle)) => image(handle).width(size).height(size).into(),
        _ => placeholder(id, name, size),
    };

    let id = String::from(id);

    sensor(picture)
        .key(id.clone())
        .on_show(move |_size| Message::Avatar(id.clone(), AvatarMessage::Show))
        .into()
}

/// The first letter of a name, or two people for a group.
fn placeholder<'a>(id: &str, name: &str, size: f32) -> Element<'a, Message> {
    let is_group = id.ends_with("@g.us");

    let content: Element<'_, Message> = if is_group {
        let side = size * 0.55;

        Icon::Group
            .draw(side, side, |colors| colors.text)
            .style(style::group_icon(name))
            .into()
    } else {
        let initial = name
            .chars()
            .find(|letter| letter.is_alphanumeric())
            .unwrap_or('#')
            .to_uppercase()
            .to_string();

        text(initial)
            .size(size * 0.42)
            .font(style::MEDIUM)
            .into()
    };

    container(content)
        .center(size)
        .style(style::avatar(name))
        .into()
}
