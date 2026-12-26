mod placed;

use iced::advanced::text::Paragraph;
use iced::widget::{Column, Space, button, column, container, mouse_area, opaque, row};
use iced::{Center, Element, Fill, padding, Vector};

use super::ellipsis::{ellipsis, measure};
use super::hover::on_hover;
use super::icon::{Icon, icon};
use super::over::over;
use super::pop_out::pop_out;
use super::soft_shadow::lifted;
use super::style::{self, Pick};
use crate::app::{Anchor, Message};

use self::placed::placed;
pub use self::placed::keep_inside;

// between the border and the entries
const EDGE: f32 = 4.0;
const ENTRY_HEIGHT: f32 = 36.0;
const LABEL_START: f32 = 44.0;
const LABEL_END: f32 = 18.0;
const SUBMENU_ROOM: f32 = 28.0;
const WIDEST: f32 = 340.0;

// how the lines of a menu look
struct Look {
    text_size: f32,
    icon_size: f32,
    icon_color: Pick,
    text_color: Pick,
    gap: f32,
}

// the drawings leave some of their box empty, what can be seen is 15 wide
const IN_MENU: Look = Look {
    text_size: 14.2,
    icon_size: 19.0,
    icon_color: |colors| colors.text,
    text_color: |colors| colors.text,
    gap: 10.0,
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

// everything outside of it closes the menu, also turning the wheel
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
    let mut lines = Column::new().width(menu_width(&groups) - 2.0 * EDGE);

    for (group_place, group) in groups.into_iter().enumerate() {
        if group_place > 0 {
            lines = lines.push(separator());
        }

        for entry in group {
            lines = lines.push(menu_line(entry));
        }
    }

    frame(container(lines).padding(EDGE), style::POPUP_RADIUS)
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

fn menu_line<'a>(entry: Entry) -> Element<'a, Message> {
    if !entry.turns_red {
        return plain_line(entry);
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
        .style(style::red_line);

    over(plain_line(entry), on_hover(shown)).into()
}

fn line_room() -> iced::Padding {
    let left = LABEL_START - IN_MENU.gap - IN_MENU.icon_size;

    padding::left(left - EDGE).right(LABEL_END - EDGE)
}

fn line_content<'a>(entry: &Entry, look: &Look) -> Element<'a, Message> {
    let mut line = row![content(entry, look)].align_y(Center);

    if entry.has_submenu {
        line = line.push(icon(Icon::Submenu, 12.0, |colors| colors.text));
    }

    line.into()
}

fn plain_line<'a>(entry: Entry) -> Element<'a, Message> {
    button(container(line_content(&entry, &IN_MENU)).center_y(Fill))
        .width(Fill)
        .height(ENTRY_HEIGHT)
        .padding(line_room())
        .style(style::menu_line)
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

    column![line].padding([4, 8]).into()
}
