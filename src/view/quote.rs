use iced::widget::image::Handle;
use iced::widget::{Column, Container, Space, container, image, row, sensor, text};
use iced::{Center, Element, Fill, Padding, Shrink, Size};

use super::ellipsis::ellipsis;
use super::icon::{Icon, icon};
use super::over::over;
use super::photo::length_label;
use super::style;
use crate::app::{App, Message, QUOTE_PICTURE, QuoteMessage, plain_words};
use crate::store::Kind;
use crate::whatsapp::preview;

const BAR_WIDTH: f32 = 4.0;
const MOST_LINES: usize = 3;
// letters in one line of a quote, only a guess because letters differ in width
const LINE_LETTERS: usize = 60;

// a message that is answered
pub struct Quoted<'a> {
    pub chat: &'a str,
    pub id: &'a str,
    // the message that answers, none while it is written
    pub carrier: Option<&'a str>,
    pub sender_name: &'a str,
    pub from_me: bool,
    pub words: &'a str,
    pub kind: Kind,
    pub seconds: Option<u32>,
}

// a message inside of another one, or above the field where it is answered
pub fn quote<'a>(app: &'a App, quoted: Quoted<'_>) -> Container<'a, Message> {
    let has_picture = quoted.kind.is_picture() || matches!(quoted.kind, Kind::Sticker | Kind::LottieSticker);
    let picture = has_picture.then(|| app.quote_pictures.get(quoted.id));
    // known to be nowhere
    let has_place = has_picture && !matches!(picture, Some(Some(None)));

    let name = ellipsis(shown_name(app, &quoted), 13.0, |colors| colors.text)
        .font(style::MEDIUM)
        .style(style::person_name(quoted.sender_name))
        .shrink();
    let words = text(shorten(&label(&quoted)))
        .size(13.5)
        .style(style::ink(|colors| colors.secondary));
    let sign = Icon::of_kind(quoted.kind).map(|shape| icon(shape, 17.0, |colors| colors.secondary));
    let words = row![].push(sign).push(words).spacing(5);

    let room = if has_place { QUOTE_PICTURE.width } else { 0.0 };
    let content = container(Column::new().push(name).push(words).spacing(4).width(Shrink))
        .padding(Padding::from([6, 9]).right(room + 14.0))
        .align_y(Center);
    let content = if has_picture {
        content.height(QUOTE_PICTURE.height).clip(true)
    } else {
        content
    };

    let bar = container(Space::new().width(BAR_WIDTH).height(Fill))
        .style(style::quote_bar(quoted.sender_name));

    // the bar is as high as the words, not as the room there is
    let line = row![bar, content].height(Shrink);
    // above the field it is as wide as the field
    let width = if quoted.carrier.is_none() { Fill } else { Shrink };
    let line = container(line).width(width);

    // the bubble can be wider than the words, the picture stays at its end
    let line: Element<'a, Message> = if has_place {
        let picture = place_for_picture(&quoted, picture.flatten().and_then(Option::as_ref));

        over(line, container(picture).align_right(Fill)).into()
    } else {
        line.into()
    };

    container(line)
        .height(Shrink)
        .style(style::quote_box)
        .clip(true)
}

fn place_for_picture<'a>(quoted: &Quoted<'_>, picture: Option<&'a Handle>) -> Element<'a, Message> {
    let Size { width, height } = QUOTE_PICTURE;
    let content: Element<'a, Message> = match picture {
        Some(picture) => image(picture).width(width).height(height).into(),
        None => Space::new().width(width).height(height).into(),
    };
    let show = QuoteMessage::Show {
        chat: String::from(quoted.chat),
        id: String::from(quoted.id),
        carrier: quoted.carrier.map(String::from),
    };

    sensor(content)
        .key(String::from(quoted.id))
        .on_show(move |_size| Message::Quote(show.clone()))
        .into()
}

fn shown_name(app: &App, quoted: &Quoted<'_>) -> String {
    match &app.own_username {
        _ if !quoted.from_me => String::from(quoted.sender_name),
        Some(username) => format!("You · @{username}"),
        None => String::from("You"),
    }
}

// "0:31 Video", or the words that came with it
fn label(quoted: &Quoted<'_>) -> String {
    let name = preview("", quoted.kind);
    let has_words = !quoted.words.is_empty() && quoted.words != name;

    match quoted.seconds {
        _ if has_words => plain_words(quoted.words),
        Some(seconds) => format!("{} {name}", length_label(seconds)),
        None => String::from(name),
    }
}

fn shorten(words: &str) -> String {
    let mut lines: Vec<&str> = words.lines().collect();
    let is_cut = lines.len() > MOST_LINES;
    lines.truncate(MOST_LINES);

    let joined = lines.join("\n");
    let most_letters = MOST_LINES * LINE_LETTERS;

    if !is_cut && joined.chars().count() <= most_letters {
        return joined;
    }

    let start: String = joined.chars().take(most_letters).collect();

    format!("{}…", start.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_named_unless_it_has_words() {
        let quoted = |words, kind, seconds| Quoted {
            chat: "",
            id: "",
            carrier: None,
            sender_name: "",
            from_me: false,
            words,
            kind,
            seconds,
        };

        assert_eq!(label(&quoted("Video", Kind::Video, Some(31))), "0:31 Video");
        assert_eq!(label(&quoted("Voice message", Kind::Voice, Some(5))), "0:05 Voice message");
        assert_eq!(label(&quoted("Look", Kind::Photo, None)), "Look");
        assert_eq!(label(&quoted("", Kind::Photo, None)), "Photo");
        assert_eq!(label(&quoted("halo", Kind::Text, None)), "halo");
    }

    #[test]
    fn a_quote_has_three_lines_at_most() {
        assert_eq!(shorten("one\ntwo"), "one\ntwo");
        assert_eq!(shorten("one\ntwo\nthree\nfour"), "one\ntwo\nthree…");
        assert_eq!(shorten(&"é".repeat(500)).chars().count(), 181);
    }
}
