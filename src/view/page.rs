use iced::widget::{Column, button, column, container, row, scrollable, text, text_input};
use iced::{Center, Element, Fill, Padding};

use super::hint::icon_button;
use super::icon::{Icon, icon};
use super::scroll_area::scroll_area;
use super::{search, style};
use crate::app::Message;

const ICON_GAP: f32 = 22.0;
const HEADER_HEIGHT: f32 = 64.0;
// how far the content is from the left edge
pub const SIDE: f32 = 21.0;
pub const SIGN: f32 = 44.0;
const ACTION_HEIGHT: f32 = 58.0;
const ROW_HEIGHT: f32 = 64.0;
const DETAILED_HEIGHT: f32 = 68.0;

// the line above a page that closes to the right or left
pub fn closed_by<'a>(title: &'a str, extra: Option<Element<'a, Message>>) -> Element<'a, Message> {
    header(icon_button(Icon::Close, "Close", Message::HidePanel), title, extra)
}

pub fn led_back_by<'a>(title: &'a str, back: Message) -> Element<'a, Message> {
    header(icon_button(Icon::Back, "Back", back), title, None)
}

// with one more button at the right
pub fn header<'a>(
    leave: Element<'a, Message>,
    title: &'a str,
    extra: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let title = text(title).size(16).width(Fill);
    let line = row![leave, title].push(extra).spacing(12).align_y(Center);

    container(line)
        .height(HEADER_HEIGHT)
        .padding([0, 12])
        .align_y(Center)
        .into()
}

pub fn scrolled<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let content = scrollable(container(content).width(Fill))
        .direction(style::scrollbar_of(6.0))
        .height(Fill)
        .style(style::hidden_scrollbar);

    scroll_area(content).into()
}

// a green circle and what it does
pub fn action_row<'a>(shape: Icon, label: &'a str, message: Message) -> Element<'a, Message> {
    let line = row![round_sign(shape), text(label).size(15)]
        .spacing(14)
        .align_y(Center);

    row_button(line, ACTION_HEIGHT, message)
}

fn round_sign<'a>(shape: Icon) -> Element<'a, Message> {
    container(icon(shape, 26.0, |colors| colors.on_accent))
        .center(SIGN)
        .style(style::badge)
        .into()
}

// what it opens and a few words about that
pub fn detailed_row<'a>(
    shape: Icon,
    label: &'a str,
    details: &'a str,
    message: Message,
) -> Element<'a, Message> {
    let details = text(details)
        .size(13.5)
        .style(style::ink(|colors| colors.secondary));
    let words = column![text(label).size(16), details].spacing(3);
    let line = row![icon(shape, 24.0, |colors| colors.secondary), words]
        .spacing(ICON_GAP)
        .align_y(Center);

    row_button(line, DETAILED_HEIGHT, message)
}

pub fn red_row<'a>(shape: Icon, label: &'a str, message: Message) -> Element<'a, Message> {
    let label = text(label).size(16).style(style::ink(|colors| colors.danger));
    let line = row![icon(shape, 24.0, |colors| colors.danger), label]
        .spacing(ICON_GAP)
        .align_y(Center);

    row_button(line, DETAILED_HEIGHT, message)
}

pub fn wide_row<'a>(content: impl Into<Element<'a, Message>>, message: Message) -> Element<'a, Message> {
    row_button(content, ROW_HEIGHT, message)
}

fn row_button<'a>(
    content: impl Into<Element<'a, Message>>,
    height: f32,
    message: Message,
) -> Element<'a, Message> {
    button(container(content).center_y(Fill))
        .width(Fill)
        .height(height)
        .padding(Padding::ZERO.left(SIDE - 10.0).right(12))
        .style(style::chat_row(false))
        .on_press(message)
        .into()
}

// the letter above contacts, or the name of a part of a page
pub fn letter<'a>(letter: char) -> Element<'a, Message> {
    let letter = text(letter)
        .size(13)
        .style(style::ink(|colors| colors.secondary));

    container(letter)
        .padding(Padding::ZERO.left(SIDE - 6.0).top(26).bottom(18))
        .into()
}

// one line of a form, its name stands above it
pub fn form_field<'a>(
    label: &'a str,
    id: Option<&'static str>,
    value: &str,
    on_input: Option<fn(String) -> Message>,
    on_submit: Message,
) -> Element<'a, Message> {
    let name = text(label)
        .size(13)
        .style(style::ink(|colors| colors.secondary));
    let mut field = text_input("", value)
        .on_input_maybe(on_input)
        .on_submit(on_submit)
        .size(15)
        .padding([10, 14])
        .style(style::form_input);

    if let Some(id) = id {
        field = field.id(id);
    }

    Column::new().push(name).push(field).spacing(6).into()
}

// changes one line of a page at its place
pub fn edit_line<'a>(
    id: &'static str,
    hint: &'static str,
    value: &str,
    on_input: fn(String) -> Message,
    save: Message,
    stop: Message,
) -> Element<'a, Message> {
    let field = text_input(hint, value)
        .id(id)
        .on_input(on_input)
        .on_submit(save.clone())
        .size(15)
        .padding(0)
        .style(style::search_input);
    let field = container(field)
        .padding([10, 14])
        .width(Fill)
        .style(style::search_field);

    row![
        field,
        icon_button(Icon::Tick, "Save", save),
        icon_button(Icon::Close, "Cancel", stop)
    ]
    .spacing(4)
    .align_y(Center)
    .into()
}

// the one thing a form does, at its end
pub fn main_button<'a>(label: &'a str, message: Option<Message>) -> Element<'a, Message> {
    let button = button(text(label).size(14).font(style::MEDIUM))
        .padding([10, 24])
        .style(style::accent_button)
        .on_press_maybe(message);

    container(button).center_x(Fill).padding([20, 0]).into()
}

pub fn quiet_words<'a>(words: &'a str) -> Element<'a, Message> {
    container(search::hint(words)).height(120).into()
}
