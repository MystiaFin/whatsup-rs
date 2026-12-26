use iced::widget::{Column, button, center, column, container, row, scrollable, text, text_input};
use iced::{Center, Element, Fill};

use super::avatar::avatar;
use super::ellipsis::ellipsis;
use super::hint::{hinted, icon_button};
use super::icon::{Icon, icon};
use super::scroll_area::scroll_area;
use super::sidebar::list_row;
use super::{style, time};
use crate::app::{App, CHAT_SEARCH, Message, OpenChat, Search, SearchMessage};
use crate::store::Hit;

const HEADER_HEIGHT: f32 = 64.0;
const AVATAR_SIZE: f32 = 48.0;

/// a match further in would be cut off
const LETTERS_BEFORE_MATCH: usize = 20;

pub fn field<'a>(
    id: &'static str,
    placeholder: &str,
    value: &str,
    focus: Message,
    on_input: fn(String) -> Message,
) -> Element<'a, Message> {
    let magnifier = button(icon(Icon::Search, 18.0, |colors| colors.secondary))
        .padding(8)
        .style(style::round_button)
        .on_press(focus);

    let input = text_input(placeholder, value)
        .id(id)
        .on_input(on_input)
        .padding(0)
        .size(15)
        .style(style::search_input);

    let mut line = row![magnifier, input].spacing(8).align_y(Center);

    if !value.is_empty() {
        let clear = button(icon(Icon::Close, 18.0, |colors| colors.secondary))
            .padding(8)
            .style(style::round_button)
            .on_press(on_input(String::new()));
        let clear = hinted(clear, "Clear");

        line = line.push(clear);
    }

    container(line)
        .height(40)
        .padding([0, 8])
        .align_y(Center)
        .style(style::search_field)
        .into()
}

/// Looks through the open chat, next to it.
pub fn panel<'a>(chat: &'a OpenChat, search: &'a Search) -> Element<'a, Message> {
    let close = icon_button(Icon::Close, "Close", Message::HidePanel);
    let title = text("Search messages").size(16).font(style::MEDIUM);

    let header = container(row![close, title].spacing(12).align_y(Center))
        .height(HEADER_HEIGHT)
        .padding([0, 12])
        .align_y(Center);

    let field = field(
        CHAT_SEARCH,
        "Search",
        &search.text,
        Message::Search(SearchMessage::ShowInChat),
        |text| Message::Search(SearchMessage::InChat(text)),
    );
    let field = container(field).padding([0, 20]);

    let wanted = search.text.trim();

    let results = if wanted.is_empty() {
        hint(format!("Search for messages with {}", chat.name))
    } else if search.hits.is_empty() {
        // nothing is known yet while the first search runs
        hint(if search.is_done { "No messages found" } else { "" })
    } else {
        let mut list = Column::new().spacing(4).padding([10, 10]);

        for hit in &search.hits {
            list = list.push(panel_row(hit, wanted, chat.is_group));
        }

        let list = scrollable(list)
            .direction(style::scrollbar_of(6.0))
            .height(Fill)
            .style(style::hidden_scrollbar);

        scroll_area(list).into()
    };

    container(column![header, field, results])
        .height(Fill)
        .into()
}

pub fn hint<'a>(words: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    let words = text(words)
        .size(14)
        .align_x(Center)
        .style(style::ink(|colors| colors.secondary));

    center(words).padding([0, 20]).into()
}

fn panel_row<'a>(hit: &'a Hit, wanted: &str, is_group: bool) -> Element<'a, Message> {
    let date = text(time::list_label(hit.sent_at))
        .size(12)
        .style(style::ink(|colors| colors.secondary));
    let words = ellipsis(summary(hit, wanted, is_group), 14.2, |colors| colors.text);

    list_row(column![date, words].spacing(4), false, open(hit))
}

/// A found message in the chat list, with the chat it is from.
pub fn hit_row<'a>(app: &'a App, hit: &'a Hit, wanted: &str) -> Element<'a, Message> {
    let is_group = hit.chat.ends_with("@g.us");

    let date = text(time::list_label(hit.sent_at))
        .size(12)
        .style(style::ink(|colors| colors.secondary));
    let name = ellipsis(hit.chat_name.as_str(), 16.0, |colors| colors.text);
    let words = ellipsis(summary(hit, wanted, is_group), 14.0, |colors| {
        colors.secondary
    });

    let first_line = row![name, date].spacing(8).align_y(Center);
    let lines = column![first_line, words].spacing(3);
    let picture = avatar(app, &hit.chat, &hit.chat_name, AVATAR_SIZE);

    list_row(
        row![picture, lines].spacing(16).align_y(Center),
        false,
        open(hit),
    )
}

fn open(hit: &Hit) -> Message {
    Message::Search(SearchMessage::OpenHit(hit.chat.clone(), hit.id.clone()))
}

fn summary(hit: &Hit, wanted: &str, is_group: bool) -> String {
    let words = snippet(&hit.text, wanted);

    if hit.from_me {
        format!("You: {words}")
    } else if is_group {
        format!("{}: {words}", hit.sender_name)
    } else {
        words
    }
}

/// One line that starts close enough to the match to show it.
fn snippet(text: &str, wanted: &str) -> String {
    let line = text.replace(['\n', '\r'], " ");

    // changes only a to z like the search does, so positions stay the same
    let place = line
        .to_ascii_lowercase()
        .find(&wanted.to_ascii_lowercase())
        .unwrap_or(0);

    let start = line[..place]
        .char_indices()
        .rev()
        .nth(LETTERS_BEFORE_MATCH)
        .map_or(0, |(start, _)| start);

    if start == 0 {
        return line;
    }

    format!("…{}", line[start..].trim_start())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snippet_shows_the_match() {
        assert_eq!(snippet("one\ntwo", "TWO"), "one two");
        assert_eq!(snippet("no match here", "x"), "no match here");

        let long = format!("{} needle in it", "é".repeat(80));
        let short = snippet(&long, "Needle");

        assert!(short.starts_with('…'));
        assert!(short.ends_with("é needle in it"));
        assert!(short.chars().count() < 40);
    }
}
