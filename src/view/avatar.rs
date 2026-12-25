use iced::widget::{container, text};
use iced::{Element, Font};

use super::icon::Icon;
use super::style;
use crate::app::Message;

/// The first letter of a name, or two people for a group.
pub fn avatar<'a>(id: &str, name: &'a str, size: f32) -> Element<'a, Message> {
    let is_group = id.ends_with("@g.us");

    if is_group {
        let side = size * 0.55;
        let people = Icon::Group
            .draw(side, side, |colors| colors.text)
            .style(style::group_icon(name));

        return container(people)
            .center(size)
            .style(style::avatar(name))
            .into();
    }

    let initial = name
        .chars()
        .find(|letter| letter.is_alphanumeric())
        .unwrap_or('#')
        .to_uppercase()
        .to_string();
    let font: Font = style::MEDIUM;

    container(text(initial).size(size * 0.42).font(font))
        .center(size)
        .style(style::avatar(name))
        .into()
}
