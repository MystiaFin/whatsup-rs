use iced::Font;

// asked for by name, otherwise a text font with black and white ones can come first
pub const EMOJI: Font = Font::with_name(if cfg!(windows) {
    "Segoe UI Emoji"
} else {
    "Noto Color Emoji"
});

// turns the letter before it into an emoji
const EMOJI_STYLE: char = '\u{fe0f}';

// cuts a text where emojis start and end. true stands for a part that is only emojis
pub fn split_emojis(text: &str) -> Vec<(bool, &str)> {
    let mut parts = Vec::new();
    let mut part_start = 0;
    let mut was_emoji = false;
    let mut letters = text.char_indices().peekable();

    while let Some((place, letter)) = letters.next() {
        let next = letters.peek().map(|(_, next)| *next);
        let is_emoji = is_picture(letter)
            || next == Some(EMOJI_STYLE)
            || (was_emoji && belongs_to_emoji(letter));

        if is_emoji != was_emoji && place > part_start {
            parts.push((was_emoji, &text[part_start..place]));
            part_start = place;
        }

        was_emoji = is_emoji;
    }

    if part_start < text.len() {
        parts.push((was_emoji, &text[part_start..]));
    }

    parts
}

fn is_picture(letter: char) -> bool {
    matches!(letter, '\u{1f000}'..='\u{1faff}')
}

// joins several to one, or says what kind it is
fn belongs_to_emoji(letter: char) -> bool {
    matches!(
        letter,
        EMOJI_STYLE | '\u{200d}' | '\u{20e3}' | '\u{e0020}'..='\u{e007f}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emojis_are_kept_whole() {
        assert_eq!(split_emojis("ok"), [(false, "ok")]);
        assert_eq!(
            split_emojis("I ❤️ it 👋🏽!"),
            [(false, "I "), (true, "❤️"), (false, " it "), (true, "👋🏽"), (false, "!")]
        );
        assert_eq!(split_emojis("👨‍👩‍👧"), [(true, "👨‍👩‍👧")]);
        assert_eq!(split_emojis(""), []);
    }
}
