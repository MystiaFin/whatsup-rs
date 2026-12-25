use iced::widget::{Column, Space, container, row, text};
use iced::{Element, Fill, Shrink};

use super::ellipsis::ellipsis;
use super::style;
use crate::app::Message;

const BAR_WIDTH: f32 = 4.0;
const MOST_LINES: usize = 3;
// letters in one line of a quote, only a guess because letters differ in width
const LINE_LETTERS: usize = 60;

// a message inside of another one, or above the field where it is answered
pub fn quote<'a>(sender_name: &str, from_me: bool, words: &str) -> Element<'a, Message> {
    let shown_name = if from_me { "You" } else { sender_name };
    let name = ellipsis(String::from(shown_name), 12.8, |colors| colors.text)
        .font(style::MEDIUM)
        .style(style::person_name(sender_name))
        .shrink();

    let words = text(shorten(words))
        .size(13)
        .style(style::ink(|colors| colors.secondary));

    let content = Column::new()
        .push(name)
        .push(words)
        .spacing(2)
        .width(Shrink);

    let bar = container(Space::new().width(BAR_WIDTH).height(Fill))
        .style(style::quote_bar(sender_name));

    // the bar is as high as the words, not as the room there is
    let line = row![bar, container(content).padding([5, 9])].height(Shrink);

    container(line)
        .height(Shrink)
        .style(style::quote_box)
        .clip(true)
        .into()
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
    fn a_quote_has_three_lines_at_most() {
        assert_eq!(shorten("one\ntwo"), "one\ntwo");
        assert_eq!(shorten("one\ntwo\nthree\nfour"), "one\ntwo\nthree…");
        assert_eq!(shorten(&"é".repeat(500)).chars().count(), 181);
    }
}
