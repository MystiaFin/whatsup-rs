use whatsapp_rust::prelude::{Jid, MessageExt, ProtoMessage, wa};

use crate::store::{Kind, Mentioned, NewMessage, Quote};

use super::{Content, Shown, Timer, quote_text, read, to_seconds};

// the part of a stored message that comes from its content
pub fn to_store(message: &wa::Message, shown: Shown, sent_at: i64) -> NewMessage {
    let may_be_kept = shown.kind != Kind::ViewOnce;
    let expires_at = read_timer(message).map(|timer| sent_at + i64::from(timer.seconds));

    NewMessage {
        text: shown.text,
        kind: shown.kind,
        media: shown.media,
        proto: may_be_kept.then(|| message.encode_to_vec()),
        quote: read_quote(message),
        is_edited: message.edited_message.is_set(),
        sent_at,
        expires_at,
        ..NewMessage::default()
    }
}

// none unless it is a video, a sound or a document
pub fn read_stored_file(proto: &[u8]) -> Option<NewMessage> {
    let message = wa::Message::decode_from_slice(proto).ok()?;

    match read(&message) {
        Content::Show(shown) if shown.kind.has_file() && shown.kind != Kind::Photo => {
            Some(to_store(&message, shown, 0))
        }
        _ => None,
    }
}

// the timer of the chat as this message knows it, none when it stays for ever
pub fn read_timer(message: &wa::Message) -> Option<Timer> {
    let seconds = message.get_base_message().get_ephemeral_expiration()?;
    let set_at = message
        .context_info()
        .and_then(|context| context.ephemeral_setting_timestamp)
        .map(to_seconds);

    Some(Timer { seconds, set_at })
}

// the ids are written behind an @ in its text
pub fn read_mentioned(message: &wa::Message) -> Mentioned {
    let Some(context) = message.context_info() else {
        return Mentioned::default();
    };

    Mentioned {
        people: context.mentioned_jid.iter().map(|id| remove_device(id)).collect(),
        has_everyone: context.non_jid_mentions.is_some_and(|count| count > 0),
    }
}

pub fn find_mentions(proto: &[u8]) -> Option<Mentioned> {
    let message = wa::Message::decode_from_slice(proto).ok()?;

    Some(read_mentioned(&message))
}

// whether the message names one of these people or answers one of them
pub fn mentions_any(message: &wa::Message, people: &[String]) -> bool {
    let Some(context) = message.context_info() else {
        return false;
    };

    if read_mentioned(message).has_everyone {
        return true;
    }

    let mut named_ids = context.mentioned_jid.clone();

    if context.quoted_message.is_set() {
        named_ids.extend(context.participant.clone());
    }

    named_ids
        .iter()
        .any(|id| people.contains(&remove_device(id)))
}

// what kind of message is answered, and for how long it plays
pub fn read_quoted(proto: &[u8]) -> Option<(Kind, Option<u32>)> {
    let message = wa::Message::decode_from_slice(proto).ok()?;
    let context = message.context_info()?;

    match read(context.quoted_message.as_option()?) {
        Content::Show(shown) => Some((shown.kind, shown.media.and_then(|media| media.facts.seconds))),
        _ => None,
    }
}

// how far it went from chat to chat, 0 for one that was written here
pub fn read_forwarded(proto: &[u8]) -> u32 {
    let Ok(message) = wa::Message::decode_from_slice(proto) else {
        return 0;
    };
    let Some(context) = message.context_info() else {
        return 0;
    };

    let score = context.forwarding_score.unwrap_or(0);

    if context.is_forwarded == Some(true) { score.max(1) } else { score }
}

// a small copy of the picture that is answered
pub fn quoted_thumbnail(proto: &[u8]) -> Option<Vec<u8>> {
    let message = wa::Message::decode_from_slice(proto).ok()?;
    let context = message.context_info()?;
    let quoted = context.quoted_message.as_option()?.get_base_message();

    if let Some(photo) = quoted.image_message.as_option() {
        return photo.jpeg_thumbnail.clone();
    }

    if let Some(video) = quoted.video_message.as_option().or(quoted.ptv_message.as_option()) {
        return video.jpeg_thumbnail.clone();
    }

    quoted.sticker_message.as_option()?.png_thumbnail.clone()
}

fn read_quote(message: &wa::Message) -> Option<Quote> {
    let context = message.context_info()?;
    let quoted = context.quoted_message.as_option()?;

    let text = match read(quoted) {
        Content::Show(shown) => quote_text(shown.words(), shown.kind),
        _ => String::new(),
    };

    Some(Quote {
        id: context.stanza_id.clone()?,
        sender: remove_device(context.participant.as_deref()?),
        text,
    })
}

// ids in a message can name one device of a person
fn remove_device(id: &str) -> String {
    match id.parse::<Jid>() {
        Ok(jid) => jid.to_non_ad_string(),
        Err(_) => String::from(id),
    }
}
