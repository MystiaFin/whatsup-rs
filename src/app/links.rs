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
}

pub fn split_links(text: &str) -> Vec<TextPart<'_>> {
    let mut parts = Vec::new();
    let mut words_start = 0;

    for word in text.split(is_border) {
        let link = trim_marks(word);

        let Some(address) = read_address(link) else {
            continue;
        };

        // both are slices of the same text
        let link_start = link.as_ptr() as usize - text.as_ptr() as usize;

        if link_start > words_start {
            parts.push(TextPart {
                text: &text[words_start..link_start],
                address: None,
            });
        }

        parts.push(TextPart {
            text: link,
            address: Some(address),
        });
        words_start = link_start + link.len();
    }

    if words_start < text.len() {
        parts.push(TextPart {
            text: &text[words_start..],
            address: None,
        });
    }

    parts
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
