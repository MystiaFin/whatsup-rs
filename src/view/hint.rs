use std::time::Duration;

use iced::Element;
use iced::widget::tooltip::{self, Position};
use iced::widget::{Button, button, container, row, text};

use super::icon::{Icon, icon};
use super::style;
use crate::app::{Message, Shortcut};

const DELAY: Duration = Duration::from_millis(400);

// the name of a button without words, in a dark box while the pointer rests on it
pub fn hinted<'a>(
    content: impl Into<Element<'a, Message>>,
    label: &'a str,
) -> Element<'a, Message> {
    show(content, label, None, Position::Bottom)
}

// for what stands at the lower edge
pub fn hinted_above<'a>(
    content: impl Into<Element<'a, Message>>,
    label: &'a str,
) -> Element<'a, Message> {
    show(content, label, None, Position::Top)
}

pub fn hinted_beside<'a>(
    content: impl Into<Element<'a, Message>>,
    label: &'a str,
) -> Element<'a, Message> {
    show(content, label, None, Position::Right)
}

pub fn hinted_with<'a>(
    content: impl Into<Element<'a, Message>>,
    label: &'a str,
    shortcut: Shortcut,
) -> Element<'a, Message> {
    show(content, label, Some(shortcut), Position::Bottom)
}

// the usual button without words
pub fn icon_button<'a>(shape: Icon, label: &'a str, message: Message) -> Element<'a, Message> {
    hinted(round_button(shape, message), label)
}

pub fn round_button<'a>(shape: Icon, message: Message) -> Button<'a, Message> {
    button(icon(shape, 24.0, |colors| colors.text))
        .padding(8)
        .style(style::round_button)
        .on_press(message)
}

fn show<'a>(
    content: impl Into<Element<'a, Message>>,
    label: &'a str,
    shortcut: Option<Shortcut>,
    position: Position,
) -> Element<'a, Message> {
    let mut words = row![text(label).size(12).color(iced::Color::WHITE)].spacing(8);

    if let Some(shortcut) = shortcut {
        let keys = text(shortcut.label())
            .size(12)
            .style(style::ink(|colors| colors.hint_keys));

        words = words.push(keys);
    }

    let hint = container(words).padding([4, 8]).style(style::hint);

    tooltip::Tooltip::new(content, hint, position)
        .gap(4)
        .delay(DELAY)
        .into()
}
