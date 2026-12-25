use crate::store::Kind;

// one line for the chat list and notifications
pub fn preview(text: &str, kind: Kind) -> &str {
    let first_line = text.lines().next().unwrap_or_default();

    match kind {
        // stickers from before the keys were stored still have a label as text
        Kind::Sticker | Kind::LottieSticker => "Sticker",
        Kind::Photo if first_line.is_empty() => "Photo",
        Kind::Photo | Kind::Text => first_line,
        Kind::Unsupported => "Message not supported here",
        Kind::ViewOnce => "View once message",
        Kind::Waiting => "Waiting for this message",
    }
}

// what an answer shows of the message it answers, a few lines of it fit
pub fn quote_text(text: &str, kind: Kind) -> String {
    const LONGEST: usize = 400;

    let words = match kind {
        Kind::Text => text,
        Kind::Photo if !text.is_empty() => text,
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
        Kind::Text | Kind::Photo | Kind::Sticker | Kind::LottieSticker => None,
    }
}
