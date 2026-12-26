mod placed;

use iced::widget::{Column, button, column, container, mouse_area, opaque, row, text};
use iced::{Center, Element, Fill, Point};

use super::icon::{Icon, icon};
use super::soft_shadow::lifted;
use super::style::{self, Pick};
use crate::app::Message;

use self::placed::placed;

const ICON_SIZE: f32 = 20.0;
const TEXT_SIZE: f32 = 15.0;
const ENTRY_HEIGHT: f32 = 36.0;
const NARROWEST: f32 = 180.0;
const WIDEST: f32 = 300.0;

// one line of a menu
pub struct Entry {
    pub icon: Icon,
    pub label: String,
    pub message: Message,
    // for what cannot be taken back
    pub is_dangerous: bool,
}

impl Entry {
    pub fn new(icon: Icon, label: impl Into<String>, message: Message) -> Self {
        Self {
            icon,
            label: label.into(),
            message,
            is_dangerous: false,
        }
    }

    pub fn dangerous(icon: Icon, label: impl Into<String>, message: Message) -> Self {
        Self {
            is_dangerous: true,
            ..Self::new(icon, label, message)
        }
    }
}

// everything outside of it closes the menu, also turning the wheel
pub fn view(content: Element<'_, Message>, at: Point) -> Element<'_, Message> {
    let frame = container(content).padding(8).style(style::popup);

    let outside = mouse_area(placed(opaque(lifted(frame, style::POPUP_RADIUS)), at))
        .on_press(Message::CloseLayer)
        .on_right_press(Message::CloseLayer)
        .on_scroll(|_delta| Message::CloseLayer);

    opaque(outside)
}

pub fn entries<'a>(entries: Vec<Entry>) -> Column<'a, Message> {
    let mut longest_label = 0;

    for entry in &entries {
        longest_label = usize::max(longest_label, entry.label.chars().count());
    }

    // buttons fill what is there, so the menu needs a width of its own
    let width = (longest_label as f32 * TEXT_SIZE * 0.55 + 64.0).clamp(NARROWEST, WIDEST);

    column(entries.into_iter().map(entry_row)).width(width)
}

pub fn entry_row<'a>(entry: Entry) -> Element<'a, Message> {
    let (icon_color, label_color): (Pick, Pick) = if entry.is_dangerous {
        (|colors| colors.danger, |colors| colors.danger)
    } else {
        (|colors| colors.secondary, |colors| colors.text)
    };

    let label = text(entry.label)
        .size(TEXT_SIZE)
        .style(style::ink(label_color));
    let line = row![icon(entry.icon, ICON_SIZE, icon_color), label]
        .spacing(12)
        .align_y(Center);

    button(container(line).center_y(Fill))
        .width(Fill)
        .height(ENTRY_HEIGHT)
        .padding([0, 12])
        .style(style::menu_entry)
        .on_press(entry.message)
        .into()
}

pub fn separator<'a>() -> Element<'a, Message> {
    let line = container(iced::widget::Space::new().width(Fill).height(1))
        .style(style::fill(|colors| colors.list_line));

    container(line).padding([6, 12]).into()
}
