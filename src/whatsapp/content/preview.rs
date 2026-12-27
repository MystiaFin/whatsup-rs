use crate::store::Kind;

// one line for the chat list and notifications
pub fn preview(text: &str, kind: Kind) -> &str {
    let first_line = text.lines().next().unwrap_or_default();

    match kind {
        // stickers from before the keys were stored still have a label as text
        Kind::Sticker | Kind::LottieSticker => "Sticker",
        Kind::Photo if first_line.is_empty() => "Photo",
        Kind::Video if first_line.is_empty() => "Video",
        Kind::Gif if first_line.is_empty() => "GIF",
        Kind::Document if first_line.is_empty() => "Document",
        Kind::VideoNote => "Video message",
        Kind::Voice => "Voice message",
        Kind::Audio => "Audio",
        Kind::Photo | Kind::Video | Kind::Gif | Kind::Document | Kind::Text | Kind::Call => first_line,
        Kind::Unsupported => "Message not supported here",
        Kind::ViewOnce => "View once message",
        Kind::Waiting => "Waiting for this message",
    }
}

// what an answer shows of the message it answers, a few lines of it fit
pub fn quote_text(text: &str, kind: Kind) -> String {
    const LONGEST: usize = 400;

    let words = match kind {
        Kind::Text | Kind::Call => text,
        kind if kind.has_file() && !text.is_empty() => text,
        _ => preview(text, kind),
    };

    words.chars().take(LONGEST).collect()
}

// what a bubble says in place of the message, none when the message can be shown
pub fn notice(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::Unsupported => Some("This message is not supported here. Open it on your phone."),
        Kind::ViewOnce => Some("View once message. Open it on your phone."),
        Kind::Waiting => Some("Waiting for this message. This may take a while."),
        _ => None,
    }
}
