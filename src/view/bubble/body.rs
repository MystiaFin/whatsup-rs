use iced::widget::text::Span;
use iced::widget::{Column, Space, column, container, rich_text, row, span, text};
use iced::{Center, Color, Element, Fill, Font, Padding, Pixels, Shrink};

use super::super::click::watch_press;
use super::super::emoji::{EMOJI, count_emojis, split_emojis};
use super::super::icon::{Icon, icon};
use super::super::over::over;
use super::super::style::{self, Pick};
use super::TIME_SIZE;
use super::footer::reserve_room;
use crate::app::{Block, BlockKind, InfoMessage, Message, NumberMessage, Part, Reach, parse_words, split_links};
use crate::store;
use crate::whatsapp;

const TEXT_SIZE: f32 = 14.2;
const LINE_HEIGHT: f32 = 19.0;
// of a message with one, two or three emojis and nothing else
const LARGE_EMOJIS: [f32; 3] = [48.0, 36.0, 28.0];

// what a long message shows at first, and what each click adds
const FIRST_LETTERS: usize = 760;
const FIRST_LINES: usize = 12;
const MORE_LETTERS: usize = 3000;
const MORE_LINES: usize = 60;

// what stands in the bubble, a notice when there is nothing else to show
pub fn words_of(message: &store::Message) -> &str {
    if message.is_deleted() && message.from_me {
        return store::DELETED_BY_ME;
    }

    whatsapp::notice(message.kind).unwrap_or(&message.text)
}

pub fn body(message: &store::Message, link_color: Color, unfolded: usize) -> Element<'_, Message> {
    let words = words_of(message);

    if message.is_deleted() || whatsapp::notice(message.kind).is_some() {
        return notice(message, words);
    }

    if let Some(size) = large_size(message) {
        // a space of that font is as wide as an emoji
        let emojis = text(words.trim().replace(' ', "")).size(size).font(EMOJI);
        let room_for_time = text(reserve_room(message)).size(TIME_SIZE).color(style::INVISIBLE);

        return column![emojis, room_for_time].into();
    }

    let shown = first_part(words, unfolded, message);
    let names = message.mentions.iter().map(|mention| mention.start..mention.end);
    let mut blocks = parse_words(shown, names.filter(|name| name.end <= shown.len()));

    // the time needs words it can stand behind
    if blocks.last().is_none_or(|last| last.kind != BlockKind::Words) {
        blocks.push(Block { kind: BlockKind::Words, parts: Vec::new() });
    }

    let last = blocks.len() - 1;
    let mut content = Column::new().spacing(4);

    for (place, block) in blocks.into_iter().enumerate() {
        let mut spans = Vec::new();

        for part in &block.parts {
            add_part(&mut spans, message, part, link_color);
        }

        if place == last {
            if shown.len() < words.len() {
                let more = Message::ReadMore(message.id.clone());

                spans.push(span("… "));
                spans.push(span("Read more").color(link_color).link(more));
            }

            spans.push(room_for_time(message, shown));
        }

        content = content.push(block_view(block.kind, spans));
    }

    // a menu opens where a number is clicked
    if has_number(shown) {
        return over(content, watch_press(|place| Message::Number(NumberMessage::PressedAt(place)))).into();
    }

    content.into()
}

fn block_view(kind: BlockKind, spans: Vec<Span<'_, Message>>) -> Element<'_, Message> {
    let pick: Pick = match kind {
        BlockKind::Quote => |colors| colors.secondary,
        BlockKind::Words | BlockKind::Code => |colors| colors.text,
    };
    let words = rich_text(spans)
        .on_link_click(|message| message)
        .size(TEXT_SIZE)
        .line_height(Pixels(LINE_HEIGHT))
        .font(style::FONT)
        .style(style::ink(pick))
        .wrapping(text::Wrapping::WordOrGlyph);

    match kind {
        BlockKind::Words => words.into(),
        BlockKind::Code => container(words).padding([5, 8]).style(style::code_box).into(),
        BlockKind::Quote => {
            let bar = container(Space::new().width(3).height(Fill)).style(style::words_bar);

            row![bar, words].spacing(8).height(Shrink).into()
        }
    }
}

fn notice<'a>(message: &store::Message, words: &'a str) -> Element<'a, Message> {
    let pick = style::time_color(message.from_me);
    let spans: Vec<Span<'a, Message>> = vec![span(words), room_for_time(message, words)];
    let words = rich_text(spans)
        .size(TEXT_SIZE)
        .line_height(Pixels(LINE_HEIGHT))
        .font(style::ITALIC)
        .style(style::ink(pick))
        .wrapping(text::Wrapping::WordOrGlyph);

    if message.is_deleted() {
        return row![icon(Icon::Blocked, 16.0, pick), words]
            .spacing(4)
            .align_y(Center)
            .into();
    }

    words.into()
}

// invisible, keeps the last line clear of the time or starts a new line for it
fn room_for_time<'a>(message: &store::Message, words: &str) -> Span<'a, Message> {
    let gap = if is_right_to_left(words) {
        "\n"
    } else {
        " \u{a0}"
    };

    span(format!("{gap}{}", reserve_room(message)))
        .size(TIME_SIZE)
        .color(style::INVISIBLE)
}

// names of people are cut out of it, the rest can have links
fn add_part<'a>(spans: &mut Vec<Span<'a, Message>>, message: &store::Message, part: &Part<'a>, link_color: Color) {
    if part.look.is_bullet {
        spans.push(span("•"));
        return;
    }

    let end = part.start + part.text.len();
    let mut added = Vec::new();
    let mut start = part.start;

    for mention in &message.mentions {
        if mention.start < start || mention.end > end {
            continue;
        }

        add_words(&mut added, &part.text[start - part.start..mention.start - part.start], link_color);

        let name = span(&part.text[mention.start - part.start..mention.end - part.start]);
        let open = |person: &String| Message::Info(InfoMessage::Open(person.clone()));

        added.push(match &mention.person {
            Some(person) => name.color(link_color).link(open(person)),
            None => name.font(style::MEDIUM),
        });
        start = mention.end;
    }

    // a link in there is not meant as one
    if part.look.is_code {
        added.push(span(part.text).font(Font::MONOSPACE).size(TEXT_SIZE - 1.0));
    } else {
        add_words(&mut added, &part.text[start - part.start..], link_color);
    }

    spans.extend(added.into_iter().map(|span| dress(span, part)));
}

fn dress<'a>(span: Span<'a, Message>, part: &Part<'_>) -> Span<'a, Message> {
    let look = part.look;
    let span = span.strikethrough(look.is_struck);

    if span.font.is_some() {
        // in a block the box is around all of it
        let is_inline = look.is_code && !part.text.contains('\n');

        return if is_inline {
            span.background(style::CODE_FILL).padding(Padding::from([0, 3]))
        } else {
            span
        };
    }

    match (look.is_bold, look.is_italic) {
        (false, false) => span,
        (false, true) => span.font(style::ITALIC),
        (true, false) => span.font(style::BOLD),
        (true, true) => span.font(Font { style: iced::font::Style::Italic, ..style::BOLD }),
    }
}

fn add_words<'a>(spans: &mut Vec<Span<'a, Message>>, words: &'a str, link_color: Color) {
    for part in split_links(words) {
        let open = match (part.address, part.reach) {
            (Some(address), _) => Some(Message::OpenLink(address)),
            (None, Some(Reach::Mail(address))) => Some(Message::OpenMail(address)),
            (None, Some(Reach::Number(number))) => Some(Message::Number(NumberMessage::Open(number))),
            (None, None) => None,
        };

        if let Some(open) = open {
            spans.push(span(part.text).link(open).color(link_color));
            continue;
        }

        for (is_emoji, part) in split_emojis(part.text) {
            let part = span(part);

            spans.push(if is_emoji { part.font(EMOJI) } else { part });
        }
    }
}

fn has_number(words: &str) -> bool {
    split_links(words)
        .iter()
        .any(|part| matches!(part.reach, Some(Reach::Number(_))))
}

fn large_size(message: &store::Message) -> Option<f32> {
    if message.kind != store::Kind::Text || message.quote.is_some() {
        return None;
    }

    let count = count_emojis(message.text.trim())?;

    LARGE_EMOJIS.get(count.checked_sub(1)?).copied()
}

// ends between two words, and never in the middle of a name
fn first_part<'a>(words: &'a str, unfolded: usize, message: &store::Message) -> &'a str {
    let most_letters = FIRST_LETTERS + unfolded * MORE_LETTERS;
    let most_lines = FIRST_LINES + unfolded * MORE_LINES;

    let by_letters = words.char_indices().nth(most_letters).map(|(place, _)| place);
    let by_lines = words.match_indices('\n').nth(most_lines - 1).map(|(place, _)| place);
    let Some(end) = by_letters.into_iter().chain(by_lines).min() else {
        return words;
    };

    let word_end = words[..end].rfind(char::is_whitespace).filter(|place| *place > end / 2);
    let end = if words[end..].starts_with(char::is_whitespace) { end } else { word_end.unwrap_or(end) };
    let name = message.mentions.iter().find(|mention| mention.start < end && end < mention.end);

    &words[..name.map_or(end, |name| name.start)]
}

// Hebrew and Arabic lines end on the left, the room for the time would be on the wrong side.
fn is_right_to_left(text: &str) -> bool {
    text.chars()
        .any(|letter| matches!(letter, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fefc}'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::made_up_message;

    #[test]
    fn a_long_message_is_shown_in_steps() {
        let message = made_up_message(false, 0);
        let words = "word ".repeat(1000);
        let lines = "a\n".repeat(80);

        assert_eq!(first_part("short", 0, &message), "short");
        assert_eq!(first_part(&words, 0, &message).len(), 759);
        assert_eq!(first_part(&words, 1, &message).len(), 3759);
        assert_eq!(first_part(&words, 2, &message), words);
        assert_eq!(first_part(&lines, 0, &message).lines().count(), FIRST_LINES);
        assert_eq!(first_part(&lines, 2, &message), lines);
        // no border of a word to end at
        assert_eq!(first_part(&"ü".repeat(900), 0, &message).chars().count(), FIRST_LETTERS);
    }

    #[test]
    fn finds_text_that_runs_to_the_left() {
        assert!(is_right_to_left("مرحبا"));
        assert!(is_right_to_left("ok שלום"));
        assert!(!is_right_to_left("halo 👋 こんにちは"));
    }
}
