use whatsapp_rust::prelude::{Jid, MessageExt, ProtoMessage, wa};

use crate::store::{Kind, NewMessage, Quote};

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

// whether the message names one of these people or answers one of them
pub fn mentions_any(message: &wa::Message, people: &[String]) -> bool {
    let Some(context) = message.context_info() else {
        return false;
    };

    let mut named_ids = context.mentioned_jid.clone();

    if context.quoted_message.is_set() {
        named_ids.extend(context.participant.clone());
    }

    named_ids
        .iter()
        .any(|id| people.contains(&remove_device(id)))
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
