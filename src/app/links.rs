use iced::Task;

use super::Message;

// addresses people write without https in front
const COMMON_ENDINGS: [&str; 12] = [
    "com", "org", "net", "io", "id", "me", "dev", "app", "co", "gg", "tv", "be",
];

// one stretch of a text
#[derive(Debug, PartialEq)]
pub struct TextPart<'a> {
    pub text: &'a str,
    // where a click leads, none for normal words
    pub address: Option<String>,
    // someone who can be written to
    pub reach: Option<Reach>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Reach {
    Mail(String),
    // digits, behind a plus or a zero
    Number(String),
}

pub fn split_links(text: &str) -> Vec<TextPart<'_>> {
    let mut parts = Vec::new();
    let mut words_start = 0;

    for word in text.split(is_border) {
        let link = trim_marks(word);

        let address = read_address(link);
        let mail = (address.is_none() && is_mail(link)).then(|| Reach::Mail(String::from(link)));

        if address.is_none() && mail.is_none() {
            continue;
        }

        // both are slices of the same text
        let link_start = link.as_ptr() as usize - text.as_ptr() as usize;

        if link_start > words_start {
            split_numbers(&text[words_start..link_start], &mut parts);
        }

        parts.push(TextPart {
            text: link,
            address,
            reach: mail,
        });
        words_start = link_start + link.len();
    }

    if words_start < text.len() {
        split_numbers(&text[words_start..], &mut parts);
    }

    parts
}

// what is left between links, cut where a phone number starts and ends
fn split_numbers<'a>(text: &'a str, parts: &mut Vec<TextPart<'a>>) {
    let mut written = 0;
    let mut before = ' ';
    let mut place = 0;

    while let Some(letter) = text[place..].chars().next() {
        let can_start = before.is_whitespace() || "([{\"':,;".contains(before);
        let number = if can_start { read_number_at(&text[place..]) } else { None };

        let Some((length, digits)) = number else {
            before = letter;
            place += letter.len_utf8();
            continue;
        };

        if place > written {
            parts.push(TextPart { text: &text[written..place], address: None, reach: None });
        }

        parts.push(TextPart {
            text: &text[place..place + length],
            address: None,
            reach: Some(Reach::Number(digits)),
        });
        place += length;
        written = place;
        before = '0';
    }

    if written < text.len() {
        parts.push(TextPart { text: &text[written..], address: None, reach: None });
    }
}

// how long it is and its digits. without a plus or a zero in front it could count anything
fn read_number_at(text: &str) -> Option<(usize, String)> {
    let first = text.chars().next().filter(|letter| matches!(letter, '+' | '0'))?;
    let mut digits = String::from(first);
    let mut end = first.len_utf8();
    let mut spaces = 0;

    for (place, letter) in text.char_indices().skip(1) {
        if letter.is_ascii_digit() {
            digits.push(letter);
            end = place + 1;
            spaces = 0;
        } else if " -()\u{a0}".contains(letter) && spaces < 2 {
            spaces += 1;
        } else {
            break;
        }
    }

    let after = text[end..].chars().next();
    let is_whole = after.is_none_or(|letter| !letter.is_alphanumeric() && letter != '/');
    let count = digits.len();
    let is_number = match first {
        '+' => (9..=16).contains(&count) && !digits.starts_with("+0"),
        _ => (9..=13).contains(&count) && !digits.starts_with("00"),
    };

    (is_whole && is_number).then_some((end, digits))
}

// only what surely is one goes to the mail program, "?" could add files to the mail
fn is_mail(word: &str) -> bool {
    let Some((name, host)) = word.split_once('@') else {
        return false;
    };
    let Some((before, ending)) = host.rsplit_once('.') else {
        return false;
    };

    let is_name = name.chars().all(|letter| letter.is_ascii_alphanumeric() || "._+-".contains(letter));
    let is_host = before.chars().all(|letter| letter.is_ascii_alphanumeric() || ".-".contains(letter));
    let is_ending = ending.len() > 1 && ending.chars().all(|letter| letter.is_ascii_alphabetic());

    !name.is_empty() && !name.starts_with('-') && !before.is_empty() && is_name && is_host && is_ending
}

pub fn site_of(address: &str) -> String {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();

    // "https://bank.example@other.example" leads to the second one
    let host = host.rsplit('@').next().unwrap_or_default();

    String::from(host.strip_prefix("www.").unwrap_or(host))
}

// invisible letters that change the direction could show another address than the real one
fn is_border(letter: char) -> bool {
    let turns_text = matches!(letter, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');

    letter.is_whitespace() || letter.is_control() || turns_text
}

// a sentence can end after a link, and a link can stand in brackets
fn trim_marks(word: &str) -> &str {
    let mut link = word.trim_start_matches(['(', '[', '{', '<', '"', '\'', '*', '_', '~']);

    loop {
        let trimmed = link.trim_end_matches(['.', ',', '!', '?', ';', ':', '"', '\'', '>', '*', '_', '~']);

        let has_loose_bracket = [('(', ')'), ('[', ']'), ('{', '}')]
            .iter()
            .any(|(open, close)| trimmed.ends_with(*close) && !trimmed.contains(*open));

        if has_loose_bracket {
            link = &trimmed[..trimmed.len() - 1];
        } else if trimmed.len() < link.len() {
            link = trimmed;
        } else {
            return link;
        }
    }
}

fn read_address(link: &str) -> Option<String> {
    if is_web_address(link) {
        return Some(String::from(link));
    }

    // an email address
    if link.contains('@') || link.contains("://") {
        return None;
    }

    let host = link.split(['/', '?', '#']).next()?;
    let name = host.split(':').next()?;
    let (before, ending) = name.rsplit_once('.')?;

    let is_name = |letter: char| letter.is_alphanumeric() || letter == '-' || letter == '.';
    let is_host = !before.is_empty() && !before.starts_with('.') && before.chars().all(is_name);
    let starts_like_web = name.len() > 4 && name.as_bytes()[..4].eq_ignore_ascii_case(b"www.");
    let is_common = COMMON_ENDINGS
        .iter()
        .any(|common| ending.eq_ignore_ascii_case(common));

    (is_host && (is_common || starts_like_web)).then(|| format!("https://{link}"))
}

// nothing else is ever opened, the text comes from strangers
fn is_web_address(address: &str) -> bool {
    let rest = ["https://", "http://"].iter().find_map(|start| {
        let found = address.get(..start.len())?;

        found.eq_ignore_ascii_case(start).then(|| &address[start.len()..])
    });

    rest.is_some_and(|rest| rest.starts_with(char::is_alphanumeric) || rest.starts_with('['))
}

pub fn open_link(address: String) -> Task<Message> {
    if !is_web_address(&address) {
        return Task::none();
    }

    open_outside(address)
}

pub fn open_mail(address: &str) -> Task<Message> {
    if !is_mail(address) {
        return Task::none();
    }

    open_outside(format!("mailto:{address}"))
}

fn open_outside(address: String) -> Task<Message> {
    let open = async {
        // finding the browser can take a moment
        let result = tokio::task::spawn_blocking(|| open::that_detached(address)).await;

        match result {
            Ok(Ok(())) => return Message::Nothing,
            Ok(Err(error)) => log::warn!("failed to open a link: {error}"),
            Err(error) => log::warn!("failed to open a link: {error}"),
        }

        Message::Toast(String::from("The link could not be opened"))
    };

    Task::future(open)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_is_where_the_link_really_leads() {
        assert_eq!(site_of("https://www.example.com/a?b=c.d"), "example.com");
        assert_eq!(site_of("https://bank.example@other.example/x"), "other.example");
    }

    fn addresses(text: &str) -> Vec<String> {
        split_links(text)
            .into_iter()
            .filter_map(|part| part.address)
            .collect()
    }

    #[test]
    fn links_are_found_without_what_stands_around_them() {
        for (text, address) in [
            ("see https://example.com/a?b=c.", "https://example.com/a?b=c"),
            ("(http://example.com)", "http://example.com"),
            ("https://example.com/a_(b)", "https://example.com/a_(b)"),
            ("HTTPS://Example.com", "HTTPS://Example.com"),
            ("www.example.travel/x, ok", "https://www.example.travel/x"),
            ("example.com!", "https://example.com"),
        ] {
            assert_eq!(addresses(text), [address], "{text}");
        }
    }

    #[test]
    fn mail_addresses_and_numbers_are_found() {
        let reached = |text| -> Vec<Reach> {
            split_links(text).into_iter().filter_map(|part| part.reach).collect()
        };
        let number = |digits: &str| vec![Reach::Number(digits.into())];

        assert_eq!(reached("write to a.b@example.com."), [Reach::Mail("a.b@example.com".into())]);
        assert_eq!(reached("call +62 812-0000-0000!"), number("+6281200000000"));
        assert_eq!(reached("(0812 0000 0001)"), number("081200000001"));
        assert_eq!(reached("+1 (202) 555-0143"), number("+12025550143"));

        for text in [
            "1234567890",
            "0.123456789",
            "5+12345678901",
            "+62",
            "+62 812-0000-0000x",
            "a@b",
            "@example.com",
            "a@example.com?attach=/etc/passwd",
            "https://example.com/+6281200000000",
            "00000000000",
        ] {
            assert_eq!(reached(text), [], "{text}");
        }

        for text in ["a +62 812-0000-0000 b", "x a@example.com y https://example.com z", "ü 0812 0000 0001"] {
            let joined: String = split_links(text).iter().map(|part| part.text).collect();

            assert_eq!(joined, text);
        }
    }

    #[test]
    fn other_words_are_no_links() {
        for text in [
            "",
            "ok.thanks",
            "3.5",
            "someone@example.com",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https://",
            "https://-x",
            ".com",
            "ü.",
            "wwwé.x",
        ] {
            assert_eq!(addresses(text), [] as [String; 0], "{text}");
        }
    }

    #[test]
    fn no_letter_gets_lost() {
        let text = "a https://example.com, b\nexample.org c";
        let joined: String = split_links(text).iter().map(|part| part.text).collect();

        assert_eq!(joined, text);
        assert_eq!(split_links(text).len(), 5);
    }

    #[test]
    fn a_link_ends_where_the_text_turns() {
        assert_eq!(addresses("https://example.com/\u{202e}moc.live"), ["https://example.com/"]);
    }
}
