mod actions;
mod card;
mod footer;
mod reactions;

pub use footer::ticks;

use iced::alignment::Horizontal;
use iced::widget::{
    Column, Space, button, column, container, rich_text, row, span, text,
};
use iced::widget::text::Span;
use iced::{Alignment, Center, Color, Element, Fill, Padding, Pixels, Shrink, padding};

use super::avatar::avatar;
use super::ellipsis::ellipsis;
use super::emoji::{EMOJI, split_emojis};
use super::icon::{Icon, icon};
use super::over::over;
use super::quote::quote;
use super::stretched::stretched;
use super::style::{self, Pick};
use super::{file, photo, sound, sticker, time};
use crate::app::{App, InfoMessage, Message, OpenChat, SearchMessage, split_links};
use crate::store::{self, Kind, ShownQuote};
use crate::whatsapp;

use self::actions::{beside, with_menu};
use self::footer::{footer, reserve_room};
use self::reactions::with_reactions;

// how much of the chat a bubble can take, the room around its text included
const PART_OF_CHAT: f32 = 0.65;
const TEXT_SIZE: f32 = 14.2;
const LINE_HEIGHT: f32 = 19.0;
const TIME_SIZE: f32 = 11.0;
const PHOTO_PADDING: f32 = 3.0;
// for the time below a file
const FOOTER_ROOM: f32 = 23.0;

// what the shadow sticks out below a bubble
pub const SHADOW: f32 = 1.0;
// from the edge of the chat to the tail
const SIDE_MARGIN: f32 = 48.0;
// one more than what sticks out, a gap would show at some screen scales
const TAIL_WIDTH: f32 = 9.0;
const TAIL_OVERLAP: f32 = 1.0;
const TAIL_HEIGHT: f32 = 13.0;
const SENDER_AVATAR: f32 = 28.0;

// The first of several bubbles in a row, on the same side and day from the same person.
pub fn starts_run(previous: Option<&store::Message>, message: &store::Message) -> bool {
    let Some(previous) = previous else {
        return true;
    };

    if previous.from_me != message.from_me {
        return true;
    }

    // my own id differs between this device and the phone
    if !message.from_me && previous.sender != message.sender {
        return true;
    }

    time::day_of(previous.sent_at) != time::day_of(message.sent_at)
}

pub fn view<'a>(
    app: &'a App,
    chat: &'a OpenChat,
    message: &'a store::Message,
    is_first: bool,
) -> Element<'a, Message> {
    let is_sticker = matches!(message.kind, Kind::Sticker | Kind::LottieSticker);
    let has_tail = is_first && !is_sticker;
    let names_sender = is_first && chat.is_group && !message.from_me;

    let content = if is_sticker {
        sticker_with_time(app, message)
    } else {
        framed(app, chat, message, names_sender, has_tail)
    };

    let content = with_reactions(with_menu(content, message), message);

    let tail: Element<'_, Message> = if has_tail {
        let shape = if message.from_me {
            Icon::TailOut
        } else {
            Icon::TailIn
        };

        shape
            .draw(TAIL_WIDTH, TAIL_HEIGHT, style::bubble_color(message.from_me))
            .into()
    } else {
        Space::new().width(TAIL_WIDTH).into()
    };

    if message.from_me {
        let bubble = row![content, tail].spacing(-TAIL_OVERLAP);

        return container(row![beside(message), bubble].height(Shrink))
            .width(Fill)
            .padding(padding::right(SIDE_MARGIN))
            .align_x(Horizontal::Right)
            .into();
    }

    let margin: Element<'_, Message> = if names_sender {
        let picture = avatar(app, &message.sender, &message.sender_name, SENDER_AVATAR);

        container(sender_button(message, picture))
            .width(SIDE_MARGIN)
            .padding(padding::left(12))
            .into()
    } else {
        Space::new().width(SIDE_MARGIN).into()
    };

    let bubble = row![tail, content].spacing(-TAIL_OVERLAP);

    row![margin, bubble, beside(message)].height(Shrink).into()
}

fn framed<'a>(
    app: &'a App,
    chat: &OpenChat,
    message: &'a store::Message,
    names_sender: bool,
    has_tail: bool,
) -> Element<'a, Message> {
    let is_photo = message.kind.is_picture();
    let is_file = message.kind.is_file();
    // it plays here, unless its file is lost
    let is_sound = matches!(message.kind, Kind::Voice | Kind::Audio) && !message.has_no_file();
    let has_text = !words_of(message).is_empty();
    let photo_state = app.photos.get(&message.id);

    // a long caption must not make the bubble wider than its photo
    let card = card::view(message, photo_state);
    let widest = if card.is_some() {
        card::WIDTH
    } else if is_photo {
        photo::size_of(message, photo_state).0
    } else if is_file {
        file::WIDTH
    } else {
        super::chat_width(app) * PART_OF_CHAT - room_around_text(false).0.x()
    };
    let mut content = Column::new().max_width(widest);

    let (edge, inset) = room_around_text(is_photo || is_file || card.is_some());

    content = content.push(card);

    if is_photo {
        content = content.push(photo::view(message, photo_state));
    }

    if is_sound {
        content = content.push(sound::view(app, message, photo_state));
    } else if is_file {
        content = content.push(file::view(message, photo_state));
    }

    // the corners of a round video are empty, the time could not be read there
    let is_round = message.kind == Kind::VideoNote;

    if (is_file && !is_sound || is_round) && !has_text {
        content = content.push(Space::new().height(FOOTER_ROOM));
    }

    if has_text {
        content = content.push(container(body(message, style::colors(&app.theme()).link)).padding(inset));
    }

    let is_on_photo = is_photo && !is_round && !has_text && photo_state.is_some_and(|photo| photo.picture.is_some());
    let (time_color, time_inset): (Pick, Padding) = if is_on_photo {
        (style::photo_text, padding::right(7).bottom(4))
    } else if has_text {
        (style::time_color(message.from_me), padding::right(inset.right))
    } else {
        (style::time_color(message.from_me), padding::right(7).bottom(4))
    };

    // the extra room below puts the time a little lower than the words
    let room_below = if has_text { 3.0 } else { 0.0 };

    let time = container(footer(message, time_color))
        .padding(time_inset)
        .align_right(Fill)
        .align_bottom(Fill);
    let content = container(content).padding(padding::bottom(room_below)).into();
    let content = below_heading(chat, message, content, names_sender.then_some(inset));

    let bubble = container(over(content, time))
        .padding(edge)
        .style(style::bubble(message.from_me, has_tail));

    with_shadow(bubble)
}

// between the bubble and what is in it, and what the text needs in addition
fn room_around_text(has_media: bool) -> (Padding, Padding) {
    // text is further from the edge than a photo
    if has_media {
        (Padding::new(PHOTO_PADDING), Padding::from([4, 5]))
    } else {
        (Padding::new(7.0).bottom(5).left(9), Padding::ZERO)
    }
}

// who wrote it, when there is room given for the name, and what it answers
fn below_heading<'a>(
    chat: &OpenChat,
    message: &'a store::Message,
    content: Element<'a, Message>,
    name_room: Option<Padding>,
) -> Element<'a, Message> {
    let content = match &message.quote {
        Some(shown_quote) => stretched(quote_button(chat, shown_quote), content).into(),
        None => content,
    };

    match name_room {
        Some(room) => stretched(container(sender_name(message)).padding(room), content).into(),
        None => content,
    }
}

fn sender_name(message: &store::Message) -> Element<'_, Message> {
    let name = ellipsis(message.sender_name.as_str(), 12.8, |colors| colors.text)
        .font(style::MEDIUM)
        .style(style::person_name(&message.sender_name))
        .shrink();

    sender_button(message, name)
}

// leads to the page about who wrote it
fn sender_button<'a>(
    message: &store::Message,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    button(content)
        .padding(0)
        .style(style::bare_button)
        .on_press(Message::Info(InfoMessage::Open(message.sender.clone())))
        .into()
}

// leads to the message that is answered
fn quote_button<'a>(chat: &OpenChat, shown_quote: &'a ShownQuote) -> Element<'a, Message> {
    let content = quote(
        &shown_quote.sender_name,
        shown_quote.from_me,
        &shown_quote.text,
    );

    button(content)
        .padding(padding::bottom(4))
        .style(style::bare_button)
        .on_press(Message::Search(SearchMessage::OpenHit(chat.id.clone(), shown_quote.id.clone())))
        .into()
}

// A strip below. The renderer needs a millisecond for each soft shadow.
pub fn with_shadow<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content)
        .padding(padding::bottom(SHADOW))
        .style(style::shadow)
        .into()
}

// what stands in the bubble, a notice when there is nothing else to show
fn words_of(message: &store::Message) -> &str {
    whatsapp::notice(message.kind).unwrap_or(&message.text)
}

fn body(message: &store::Message, link_color: Color) -> Element<'_, Message> {
    let words = words_of(message);

    // invisible, keeps the last line clear of the time or starts a new line for it
    let gap = if is_right_to_left(words) {
        "\n"
    } else {
        " \u{a0}"
    };
    let reserved = span(format!("{gap}{}", reserve_room(message)))
        .size(TIME_SIZE)
        .color(style::INVISIBLE);

    let is_deleted = message.is_deleted();
    let is_notice = is_deleted || whatsapp::notice(message.kind).is_some();
    let pick: Pick = if is_notice {
        style::time_color(message.from_me)
    } else {
        |colors| colors.text
    };
    let font = if is_notice {
        style::ITALIC
    } else {
        style::FONT
    };

    let mut spans = Vec::new();

    let mut start = 0;

    for mention in &message.mentions {
        add_words(&mut spans, &words[start..mention.start], link_color);

        let name = span(&words[mention.start..mention.end]);
        let open = |person: &String| Message::Info(InfoMessage::Open(person.clone()));

        spans.push(match &mention.person {
            Some(person) => name.color(link_color).link(open(person)),
            None => name.font(style::MEDIUM),
        });
        start = mention.end;
    }

    add_words(&mut spans, &words[start..], link_color);
    spans.push(reserved);

    let words = rich_text(spans)
        .on_link_click(|message| message)
        .size(TEXT_SIZE)
        .line_height(Pixels(LINE_HEIGHT))
        .font(font)
        .style(style::ink(pick))
        .wrapping(text::Wrapping::WordOrGlyph);

    if is_deleted {
        return row![icon(Icon::Blocked, 16.0, pick), words]
            .spacing(4)
            .align_y(Center)
            .into();
    }

    words.into()
}

fn add_words<'a>(spans: &mut Vec<Span<'a, Message>>, words: &'a str, link_color: Color) {
    for part in split_links(words) {
        if let Some(address) = part.address {
            let open = Message::OpenLink(address);

            spans.push(span(part.text).link(open).color(link_color));
            continue;
        }

        for (is_emoji, part) in split_emojis(part.text) {
            let part = span(part);

            spans.push(if is_emoji { part.font(EMOJI) } else { part });
        }
    }
}

// Hebrew and Arabic lines end on the left, the room for the time would be on the wrong side.
fn is_right_to_left(text: &str) -> bool {
    text.chars()
        .any(|letter| matches!(letter, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fefc}'))
}

fn sticker_with_time<'a>(app: &'a App, message: &'a store::Message) -> Element<'a, Message> {
    let time = container(footer(message, style::time_color(message.from_me)))
        .padding([3, 7])
        .style(style::bubble(message.from_me, false));
    let time = with_shadow(time);

    column![sticker::view(app, message), time]
        .spacing(13)
        .align_x(Alignment::End)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::made_up_message;

    const DAY: i64 = 24 * 60 * 60;

    fn message(sender: &str, from_me: bool, sent_at: i64) -> store::Message {
        store::Message {
            sender: String::from(sender),
            ..made_up_message(from_me, sent_at)
        }
    }

    #[test]
    fn a_run_ends_at_a_new_sender_side_or_day() {
        let noon = 20 * DAY + DAY / 2;
        let first = message("1@s.whatsapp.net", false, noon);

        let same = message("1@s.whatsapp.net", false, noon + 60);
        let other_sender = message("2@s.whatsapp.net", false, noon + 60);
        let other_side = message("me", true, noon + 60);
        let next_day = message("1@s.whatsapp.net", false, noon + DAY);

        assert!(starts_run(None, &first));
        assert!(!starts_run(Some(&first), &same));
        assert!(starts_run(Some(&first), &other_sender));
        assert!(starts_run(Some(&first), &other_side));
        assert!(starts_run(Some(&first), &next_day));

        // sent from here and from the phone
        let from_phone = message("9@s.whatsapp.net", true, noon + 90);
        assert!(!starts_run(Some(&other_side), &from_phone));
    }

    #[test]
    fn finds_text_that_runs_to_the_left() {
        assert!(is_right_to_left("مرحبا"));
        assert!(is_right_to_left("ok שלום"));
        assert!(!is_right_to_left("halo 👋 こんにちは"));
    }
}
