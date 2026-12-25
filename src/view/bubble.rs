mod actions;
mod footer;
mod reactions;

pub use footer::ticks;

use iced::alignment::Horizontal;
use iced::widget::{
    Column, Space, button, center, column, container, image, rich_text, row, span,
    text,
};
use iced::{Alignment, Center, Element, Fill, Padding, Pixels, Shrink, padding};

use super::avatar::avatar;
use super::ellipsis::ellipsis;
use super::emoji::{EMOJI, split_emojis};
use super::icon::{Icon, icon};
use super::over::over;
use super::presence::{Distance, presence};
use super::quote::quote;
use super::stretched::stretched;
use super::style::{self, Pick};
use super::{sticker, time};
use crate::app::{App, Message, OpenChat, Photo};
use crate::picture::fit_photo;
use crate::store::{self, Kind, ShownQuote};
use crate::whatsapp;

use self::actions::{beside, with_menu};
use self::footer::{footer, reserve_room};
use self::reactions::with_reactions;

const WIDEST: f32 = 560.0;
const TEXT_SIZE: f32 = 14.2;
const LINE_HEIGHT: f32 = 19.0;
const TIME_SIZE: f32 = 11.0;
const LARGEST_PHOTO: f32 = 330.0;
const PHOTO_PADDING: f32 = 3.0;

/// what the shadow sticks out below a bubble
pub const SHADOW: f32 = 1.0;
/// from the edge of the chat to the tail
const SIDE_MARGIN: f32 = 48.0;
/// one more than what sticks out, a gap would show at some screen scales
const TAIL_WIDTH: f32 = 9.0;
const TAIL_OVERLAP: f32 = 1.0;
const TAIL_HEIGHT: f32 = 13.0;
const SENDER_AVATAR: f32 = 28.0;

/// The first of several bubbles in a row, on the same side and day from the same person.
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

        container(picture)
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
    let is_photo = message.kind == Kind::Photo;
    let has_text = !words_of(message).is_empty();
    let photo_state = app.photos.get(&message.id);
    let photo_size = match photo_state {
        Some(Photo::Ready { width, height, .. }) => Some((*width, *height)),
        _ => message.media_size.map(fit_photo),
    };

    // a long caption must not make the bubble wider than its photo
    let widest = match photo_size {
        Some((width, _)) if is_photo => width,
        _ if is_photo => LARGEST_PHOTO,
        _ => WIDEST,
    };
    let mut content = Column::new().max_width(widest);

    // text is further from the edge than a photo
    let (edge, inset) = if is_photo {
        (Padding::new(PHOTO_PADDING), Padding::from([4, 5]))
    } else {
        (Padding::new(7.0).bottom(5).left(9), Padding::ZERO)
    };

    if is_photo {
        let picture = photo(message, photo_state, photo_size);

        content = content.push(picture);
    }

    if has_text {
        content = content.push(container(body(message)).padding(inset));
    }

    let is_on_photo = !has_text && matches!(photo_state, Some(Photo::Ready { .. }));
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
    let content = container(content).padding(padding::bottom(room_below));

    let content: Element<'_, Message> = match &message.quote {
        Some(shown_quote) => stretched(quote_button(chat, shown_quote), content).into(),
        None => content.into(),
    };

    let content: Element<'_, Message> = if names_sender {
        let name = container(sender_name(message)).padding(inset);

        stretched(name, content).into()
    } else {
        content
    };

    let bubble = container(over(content, time));

    let bubble = bubble
        .padding(edge)
        .style(style::bubble(message.from_me, has_tail));

    with_shadow(bubble)
}

fn sender_name(message: &store::Message) -> Element<'_, Message> {
    ellipsis(message.sender_name.as_str(), 12.8, |colors| colors.text)
        .font(style::MEDIUM)
        .style(style::person_name(&message.sender_name))
        .shrink()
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
        .on_press(Message::OpenHit(chat.id.clone(), shown_quote.id.clone()))
        .into()
}

/// A strip below. The renderer needs a millisecond for each soft shadow.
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

fn body(message: &store::Message) -> Element<'_, Message> {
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

    for (is_emoji, part) in split_emojis(words) {
        let part = span(part);

        spans.push(if is_emoji { part.font(EMOJI) } else { part });
    }

    spans.push(reserved);

    let words = rich_text(spans)
        .on_link_click(iced::never)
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

/// Hebrew and Arabic lines end on the left, the room for the time would be on the wrong side.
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

fn photo<'a>(
    message: &'a store::Message,
    state: Option<&'a Photo>,
    size: Option<(f32, f32)>,
) -> Element<'a, Message> {
    let (width, height) = size.unwrap_or((LARGEST_PHOTO, LARGEST_PHOTO / 2.0));

    let Some(path) = &message.media_path else {
        let hint = column![
            icon(Icon::Photo, 32.0, |colors| colors.secondary),
            text("Load photo").size(13)
        ]
        .spacing(6)
        .align_x(Center);

        let hint = container(center(hint))
            .width(width)
            .height(height)
            .style(style::photo_box);

        return button(hint)
            .padding(0)
            .style(style::bare_button)
            .on_press_with(|| Message::LoadImage(message.id.clone()))
            .into();
    };

    let picture: Element<'_, Message> = match state {
        Some(Photo::Ready { handle, .. }) => image(handle).width(width).height(height).into(),
        Some(Photo::Failed) => container(center(text("This photo cannot be shown").size(13)))
            .width(width)
            .height(height)
            .style(style::photo_box)
            .into(),
        _ => container(Space::new().width(width).height(height))
            .style(style::photo_box)
            .into(),
    };

    let picture = button(picture)
        .padding(0)
        .style(style::bare_button)
        .on_press_with(|| Message::OpenImage(path.clone()));

    let is_missing = state.is_none();
    let visibility = presence(move |distance| match distance {
        Distance::Far if !is_missing => Some(Message::HidePhoto(message.id.clone())),
        Distance::Visible | Distance::Close if is_missing => {
            Some(Message::ShowPhoto(message.id.clone()))
        }
        _ => None,
    });

    over(picture, visibility).into()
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
