mod placed;

use iced::advanced::text::Paragraph;
use iced::border::Radius;
use iced::widget::{Column, Space, button, column, container, mouse_area, opaque, row};
use iced::{Center, Element, Fill, Vector, padding};

use super::ellipsis::{ellipsis, measure};
use super::hover::on_hover;
use super::icon::{Icon, icon};
use super::over::over;
use super::pop_out::pop_out;
use super::soft_shadow::lifted;
use super::style::{self, Pick};
use crate::app::{Anchor, Message};

use self::placed::placed;

// above the first and below the last entry
const EDGE: f32 = 5.0;
const ENTRY_HEIGHT: f32 = 32.5;
const LABEL_START: f32 = 40.0;
const LABEL_END: f32 = 16.0;
const SUBMENU_ROOM: f32 = 28.0;
const WIDEST: f32 = 340.0;

// how the lines of a menu or a page look
struct Look {
    text_size: f32,
    icon_size: f32,
    icon_color: Pick,
    text_color: Pick,
    gap: f32,
}

// the drawings leave some of their box empty, what can be seen is 14 wide
const IN_MENU: Look = Look {
    text_size: 13.0,
    icon_size: 17.0,
    icon_color: |colors| colors.text,
    text_color: |colors| colors.text,
    gap: 10.0,
};
const ON_PAGE: Look = Look {
    text_size: 15.0,
    icon_size: 20.0,
    icon_color: |colors| colors.secondary,
    text_color: |colors| colors.text,
    gap: 12.0,
};

// one line of a menu
pub struct Entry {
    pub icon: Icon,
    pub label: String,
    pub message: Message,
    // red on a page, menus do not tell
    pub is_dangerous: bool,
    // in a menu, while the pointer is on it
    pub turns_red: bool,
    // more to choose from follows
    pub has_submenu: bool,
}

impl Entry {
    pub fn new(icon: Icon, label: impl Into<String>, message: Message) -> Self {
        Self {
            icon,
            label: label.into(),
            message,
            is_dangerous: false,
            turns_red: false,
            has_submenu: false,
        }
    }
}

// everything outside of it closes the menu, also turning the wheel. the lead is how much of it
// comes before the point, to the left and above
pub fn view(
    content: Element<'_, Message>,
    at: Anchor,
    lead: Vector,
    scale: f32,
    name: String,
) -> Element<'_, Message> {
    let content = pop_out(content, at.point, scale, name);

    let outside = mouse_area(placed(content, at, lead))
        .on_press(Message::CloseLayer)
        .on_right_press(Message::CloseLayer)
        .on_scroll(|_delta| Message::CloseLayer);

    opaque(outside)
}

// one floating box, a layer can have several
pub fn frame<'a>(
    content: impl Into<Element<'a, Message>>,
    radius: f32,
) -> Element<'a, Message> {
    let frame = container(content).style(style::popup(radius));

    lifted(opaque(frame), radius)
}

// a line lies between the groups
pub fn menu<'a>(groups: Vec<Vec<Entry>>) -> Element<'a, Message> {
    let groups: Vec<_> = groups.into_iter().filter(|group| !group.is_empty()).collect();
    let last_group = groups.len().saturating_sub(1);
    let mut lines = Column::new().width(menu_width(&groups));

    for (group_place, group) in groups.into_iter().enumerate() {
        if group_place > 0 {
            lines = lines.push(separator());
        }

        let last_entry = group.len() - 1;

        for (place, entry) in group.into_iter().enumerate() {
            let inner = style::POPUP_RADIUS - EDGE;
            let mut radius = Radius::new(0.0);

            if group_place == 0 && place == 0 {
                radius = radius.top(inner);
            }

            if group_place == last_group && place == last_entry {
                radius = radius.bottom(inner);
            }

            lines = lines.push(menu_line(entry, radius));
        }
    }

    frame(container(lines).padding([EDGE, 0.0]), style::POPUP_RADIUS)
}

// buttons fill what is there, so a menu needs a width of its own
pub fn menu_width(groups: &[Vec<Entry>]) -> f32 {
    let mut widest = 0.0;

    for entry in groups.iter().flatten() {
        widest = f32::max(widest, width_of(entry));
    }

    f32::min(widest, WIDEST)
}

fn width_of(entry: &Entry) -> f32 {
    let label = measure(&entry.label, IN_MENU.text_size, style::FONT);
    let submenu = if entry.has_submenu { SUBMENU_ROOM } else { 0.0 };

    LABEL_START + label.min_width().ceil() + LABEL_END + submenu
}

fn menu_line<'a>(entry: Entry, radius: Radius) -> Element<'a, Message> {
    if !entry.turns_red {
        return plain_line(entry, radius);
    }

    let red = Look {
        icon_color: |colors| colors.danger,
        text_color: |colors| colors.danger,
        ..IN_MENU
    };
    let shown = container(line_content(&entry, &red))
        .width(Fill)
        .height(ENTRY_HEIGHT)
        .padding(line_room())
        .align_y(Center)
        .style(style::red_line(radius));

    over(plain_line(entry, radius), on_hover(shown)).into()
}

fn line_room() -> iced::Padding {
    let left = LABEL_START - IN_MENU.gap - IN_MENU.icon_size;

    padding::left(left).right(LABEL_END)
}

fn line_content<'a>(entry: &Entry, look: &Look) -> Element<'a, Message> {
    let mut line = row![content(entry, look)].align_y(Center);

    if entry.has_submenu {
        line = line.push(icon(Icon::Submenu, 12.0, |colors| colors.text));
    }

    line.into()
}

fn plain_line<'a>(entry: Entry, radius: Radius) -> Element<'a, Message> {
    button(container(line_content(&entry, &IN_MENU)).center_y(Fill))
        .width(Fill)
        .height(ENTRY_HEIGHT)
        .padding(line_room())
        .style(style::menu_line(radius))
        .on_press(entry.message)
        .into()
}

// the same entry on a page, larger
pub fn entry_row<'a>(entry: Entry) -> Element<'a, Message> {
    let look = if entry.is_dangerous {
        Look {
            icon_color: |colors| colors.danger,
            text_color: |colors| colors.danger,
            ..ON_PAGE
        }
    } else {
        ON_PAGE
    };

    button(container(content(&entry, &look)).center_y(Fill))
        .width(Fill)
        .height(36)
        .padding([0, 12])
        .style(style::menu_entry)
        .on_press(entry.message)
        .into()
}

fn content<'a>(entry: &Entry, look: &Look) -> Element<'a, Message> {
    let label = ellipsis(entry.label.clone(), look.text_size, look.text_color);

    row![icon(entry.icon, look.icon_size, look.icon_color), label]
        .spacing(look.gap)
        .align_y(Center)
        .into()
}

fn separator<'a>() -> Element<'a, Message> {
    let line = container(Space::new().width(Fill).height(1))
        .style(style::fill(|colors| colors.list_line));

    column![line].padding([3, 11]).into()
}
