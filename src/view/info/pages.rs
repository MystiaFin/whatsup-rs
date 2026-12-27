use iced::widget::{Column, Row, center_x, column, container, row, text};
use iced::{Center, Element, Fill, Padding};

use super::super::ellipsis::ellipsis;
use super::super::icon::{Icon, icon};
use super::super::sidebar::list_row;
use super::super::spinner::spinner;
use super::super::{page, style, time};
use super::sections::SIDE;
use crate::app::{Info, InfoMessage, Message, SearchMessage, plain_words};
use crate::store;
use crate::whatsapp;

const DIGITS_PER_BLOCK: usize = 5;
const BLOCKS_PER_LINE: usize = 4;

// a click leads to the place in the chat
pub fn starred<'a>(info: &'a Info, messages: &'a [store::Message]) -> Element<'a, Message> {
    let back = page::led_back_by("Starred messages", Message::Info(InfoMessage::LeavePage));

    if messages.is_empty() {
        return column![back, page::quiet_words("No starred messages")].into();
    }

    let mut list = Column::new();

    for message in messages {
        let sender = if message.from_me { "You" } else { &message.sender_name };
        let date = text(time::list_label(message.sent_at))
            .size(12)
            .style(style::ink(|colors| colors.secondary));
        let first_line = row![ellipsis(sender, 14.5, |colors| colors.text), date]
            .spacing(8)
            .align_y(Center);
        let words = plain_words(whatsapp::preview(&message.text, message.kind));
        let words = ellipsis(words, 13.5, |colors| colors.secondary);
        let open = SearchMessage::OpenHit(info.id.clone(), message.id.clone());

        list = list.push(list_row(
            column![first_line, words].spacing(3),
            false,
            Message::Search(open),
        ));
    }

    column![back, page::scrolled(container(list).padding([0.0, SIDE]))]
        .height(Fill)
        .into()
}

pub fn encryption<'a>(
    info: &'a Info,
    code: Option<&'a Result<String, String>>,
) -> Element<'a, Message> {
    let is_group = info.id.ends_with("@g.us");
    let title = if is_group { "Encryption" } else { "Verify security code" };
    let back = page::led_back_by(title, Message::Info(InfoMessage::LeavePage));

    let sign = container(icon(Icon::Lock, 40.0, |colors| colors.on_accent))
        .center(80)
        .style(style::badge);
    let words = "Messages and calls are end-to-end encrypted. Only the people in this chat can \
                 read, listen to or share them.";
    let mut content = column![center_x(sign), quiet(words)].spacing(28);

    if !is_group {
        let digits: Element<'a, Message> = match code {
            None => center_x(spinner(28.0, |colors| colors.secondary)).into(),
            Some(Ok(code)) => center_x(digit_lines(code)).into(),
            Some(Err(_)) => quiet("The code could not be loaded. Try again when both of you are online."),
        };
        let how = "To verify that nobody else can read along, open this chat in WhatsApp on the \
                   other phone and compare these numbers. They have to be the same.";

        content = content.push(digits).push(quiet(how));
    }

    let content = container(content).padding(Padding::from([28.0, 32.0]));

    column![back, page::scrolled(content)].height(Fill).into()
}

fn quiet<'a>(words: &'a str) -> Element<'a, Message> {
    text(words)
        .size(14)
        .width(Fill)
        .center()
        .style(style::ink(|colors| colors.secondary))
        .into()
}

// in blocks, so two people can read them to each other
fn digit_lines<'a>(code: &str) -> Element<'a, Message> {
    let mut lines = Column::new().spacing(10);

    for blocks in blocks_of(code).chunks(BLOCKS_PER_LINE) {
        let mut line = Row::new().spacing(18);

        for block in blocks {
            line = line.push(text(block.clone()).size(17));
        }

        lines = lines.push(line);
    }

    lines.into()
}

fn blocks_of(code: &str) -> Vec<String> {
    let digits: Vec<char> = code.chars().collect();

    digits
        .chunks(DIGITS_PER_BLOCK)
        .map(|block| block.iter().collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_read_in_blocks_of_five() {
        assert_eq!(blocks_of(&"0123456789".repeat(6)).len(), 12);
        assert_eq!(blocks_of("0123456789"), ["01234", "56789"]);
    }
}
