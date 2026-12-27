mod card;
mod describe;
mod file;
mod preview;
mod stored;

pub use card::{has_large_picture, read_card, read_stored_card};
pub use preview::{notice, preview, quote_text};
pub use stored::{find_mentions, mentions_any, quoted_thumbnail, read_forwarded, read_mentioned, read_quoted, read_stored_file, read_timer, to_store};

use whatsapp_rust::prelude::{MessageExt, MessageField, ProtoMessage, wa};

use super::call_log::read_length;
use crate::store::{CallOutcome, FileFacts, Kind, Media};

use self::card::find_card;
use self::describe::describe;
pub use self::file::read_wave;
use self::file::read_file;

const DAY_SECONDS: i64 = 24 * 60 * 60;
// what whatsapp uses when a pin does not say how long it stays
pub const USUAL_PIN_SECONDS: i64 = 7 * DAY_SECONDS;

// what a WhatsApp message means for the chat view
#[derive(Debug, PartialEq)]
pub enum Content {
    Show(Shown),
    Edit {
        id: String,
        text: String,
    },
    Delete {
        id: String,
    },
    React {
        id: String,
        // empty takes the reaction back
        emoji: String,
    },
    Pin {
        id: String,
        // none takes the pin away
        duration_seconds: Option<i64>,
    },
    // a disappearing message stays after all, or not any more
    Keep {
        id: String,
        is_kept: bool,
    },
    Timer(Timer),
    // key exchanges and other things nobody has to see
    Nothing,
}

#[derive(Debug, Default, PartialEq)]
pub struct Shown {
    pub text: String,
    pub kind: Kind,
    // none when there is no file
    pub media: Option<Media>,
}

impl Shown {
    // a document without a caption at least has a name
    pub fn words(&self) -> &str {
        let media = self.media.as_ref();
        let name = media.and_then(|media| media.facts.name.as_deref());

        name.filter(|_| self.text.is_empty()).unwrap_or(&self.text)
    }
}

// how long new messages stay in a chat
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timer {
    // 0 keeps them for ever
    pub seconds: u32,
    // unix seconds, none when the sender did not say when it was chosen
    pub set_at: Option<i64>,
}

pub fn read(message: &wa::Message) -> Content {
    // must not be stored in any form, so this comes first
    if message.is_view_once() {
        return show_kind(Kind::ViewOnce);
    }

    let base = message.get_base_message();

    if let Some(protocol) = base.protocol_message.as_option() {
        return read_protocol(protocol);
    }

    if let Some(change) = read_change(base) {
        return change;
    }

    if let Some(text) = message.text_content() {
        return Content::Show(Shown {
            text: String::from(text),
            media: find_card(base),
            ..Shown::default()
        });
    }

    if let Some(photo) = base.image_message.as_option() {
        return Content::Show(Shown {
            text: photo.caption.clone().unwrap_or_default(),
            kind: Kind::Photo,
            media: Some(Media {
                // without a key it is one from here that was not uploaded yet
                proto: photo.media_key.is_some().then(|| photo.encode_to_vec()),
                width: photo.width,
                height: photo.height,
                ..Media::default()
            }),
        });
    }

    if let Some(sticker) = base.sticker_message.as_option() {
        let is_wrapped = message.lottie_sticker_message.is_set();
        let is_lottie = is_wrapped || sticker.is_lottie == Some(true);
        let kind = if is_lottie {
            Kind::LottieSticker
        } else {
            Kind::Sticker
        };

        return Content::Show(Shown {
            text: String::new(),
            kind,
            media: Some(Media {
                proto: Some(sticker.encode_to_vec()),
                width: sticker.width,
                height: sticker.height,
                ..Media::default()
            }),
        });
    }

    if let Some(file) = read_file(base) {
        return Content::Show(file);
    }

    if let Some(call) = base.call_log_messsage.as_option() {
        return Content::Show(read_call_line(call));
    }

    if let Some(text) = describe(base) {
        return show_text(&text);
    }

    if is_silent(base) {
        return Content::Nothing;
    }

    show_kind(Kind::Unsupported)
}

fn read_call_line(call: &wa::message::CallLogMessage) -> Shown {
    use wa::message::call_log_message::CallOutcome as Outcome;

    let outcome = match call.call_outcome {
        Some(Outcome::CONNECTED | Outcome::ACCEPTED_ELSEWHERE | Outcome::ONGOING) => CallOutcome::Answered,
        Some(Outcome::REJECTED) => CallOutcome::Declined,
        _ => CallOutcome::Missed,
    };
    let facts = FileFacts {
        seconds: read_length(call.duration_secs),
        ..FileFacts::default()
    };

    Shown {
        text: String::from(outcome.describe(call.is_video == Some(true))),
        kind: Kind::Call,
        media: Some(Media { facts, ..Media::default() }),
    }
}

// the words and the length, none for any other message
pub fn read_stored_call(proto: &[u8]) -> Option<(String, Option<u32>)> {
    let message = wa::Message::decode_from_slice(proto).ok()?;
    let call = message.get_base_message().call_log_messsage.as_option()?;
    let Shown { text, media, .. } = read_call_line(call);

    Some((text, media.and_then(|media| media.facts.seconds)))
}

fn show_text(text: &str) -> Content {
    Content::Show(Shown {
        text: String::from(text),
        ..Shown::default()
    })
}

fn show_kind(kind: Kind) -> Content {
    Content::Show(Shown {
        kind,
        ..Shown::default()
    })
}

fn read_protocol(protocol: &wa::message::ProtocolMessage) -> Content {
    use wa::message::protocol_message::Type;

    if protocol.r#type == Some(Type::EPHEMERAL_SETTING) {
        return Content::Timer(Timer {
            seconds: protocol.ephemeral_expiration.unwrap_or(0),
            set_at: protocol.ephemeral_setting_timestamp.map(to_seconds),
        });
    }

    let Some(id) = read_target_id(&protocol.key) else {
        return Content::Nothing;
    };

    if protocol.r#type == Some(Type::REVOKE) {
        return Content::Delete { id };
    }

    let Some(edited) = protocol.edited_message.as_option() else {
        return Content::Nothing;
    };

    let new_text = edited.text_content().or_else(|| edited.get_caption());

    match new_text {
        Some(text) => Content::Edit {
            id,
            text: String::from(text),
        },
        None => Content::Nothing,
    }
}

// things that belong to a message that is already here, none for anything else
fn read_change(message: &wa::Message) -> Option<Content> {
    if let Some(reaction) = message.reaction_message.as_option() {
        return Some(Content::React {
            id: read_target_id(&reaction.key)?,
            emoji: reaction.text.clone().unwrap_or_default(),
        });
    }

    if let Some(pin) = message.pin_in_chat_message.as_option() {
        use wa::message::pin_in_chat_message::Type;

        let is_pinned = pin.r#type == Some(Type::PIN_FOR_ALL);
        let duration_seconds = message
            .message_context_info
            .as_option()
            .and_then(|context| context.message_add_on_duration_in_secs)
            .map_or(USUAL_PIN_SECONDS, i64::from);

        return Some(Content::Pin {
            id: read_target_id(&pin.key)?,
            duration_seconds: is_pinned.then_some(duration_seconds),
        });
    }

    let keep = message.keep_in_chat_message.as_option()?;

    Some(Content::Keep {
        id: read_target_id(&keep.key)?,
        is_kept: keep.keep_type == Some(wa::KeepType::KEEP_FOR_ALL),
    })
}

fn read_target_id(key: &MessageField<wa::MessageKey>) -> Option<String> {
    key.as_option()?.id.clone()
}

// has nothing in it that a person would want to know about
fn is_silent(message: &wa::Message) -> bool {
    let is_background = message.poll_update_message.is_set()
        || message.poll_add_option_message.is_set()
        || message.enc_reaction_message.is_set()
        || message.enc_event_response_message.is_set()
        || message.enc_comment_message.is_set()
        || message.secret_encrypted_message.is_set()
        || message.scheduled_call_edit_message.is_set()
        || message.sticker_sync_rmr_message.is_set()
        || message.message_history_bundle.is_set()
        || message.message_history_notice.is_set()
        || message.group_root_key_share.is_set()
        || message.root_secret_distribute_message.is_set()
        || message.call.is_set()
        || message.chat.is_set()
        // its photos and videos come as messages of their own
        || message.album_message.is_set();

    if is_background {
        return true;
    }

    let mut rest = message.clone();
    let keys = rest.sender_key_distribution_message.take();
    let fast_keys = rest.fast_ratchet_key_sender_key_distribution_message.take();
    let context = rest.message_context_info.take();

    // a part that is there without a value still counts, comparing would miss it
    let is_empty = rest.encode_to_vec().is_empty();
    let has_keys = keys.is_some() || fast_keys.is_some();

    // a kind the library has never heard of leaves only the context behind
    is_empty && (has_keys || context.is_none())
}

// WhatsApp mixes seconds and milliseconds
pub fn to_seconds(seconds_or_milliseconds: i64) -> i64 {
    const FIRST_MILLISECONDS: i64 = 100_000_000_000;

    if seconds_or_milliseconds >= FIRST_MILLISECONDS {
        return seconds_or_milliseconds / 1000;
    }

    seconds_or_milliseconds
}

#[cfg(test)]
mod tests;
