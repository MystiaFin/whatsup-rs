use whatsapp_rust::prelude::{ProtoMessage, wa};

use super::Problem;
use super::super::content::to_seconds;
use crate::store::{SavedSticker, Store};

// someone joined, a name changed: a message without content
pub fn import_system_message(
    chat: &str,
    id: &str,
    sent_at: i64,
    info: &wa::WebMessageInfo,
    store: &Store,
) -> Result<(), Problem> {
    store.add_system_message(chat, id, sent_at, &info.encode_to_vec())?;

    Ok(())
}

pub fn import_sticker(
    sticker: &wa::StickerMetadata,
    is_favorite: bool,
    store: &Store,
) -> Result<(), Problem> {
    // without it nobody can tell two of them apart
    let Some(file_hash) = &sticker.file_sha256 else {
        return Ok(());
    };

    store.save_sticker(&SavedSticker {
        file_hash: file_hash.to_vec(),
        is_favorite,
        used_at: sticker.last_sticker_sent_ts.map_or(0, to_seconds),
        weight: sticker.weight.unwrap_or(0.0).into(),
        proto: sticker.encode_to_vec(),
    })?;

    Ok(())
}

pub fn import_call(call: &wa::CallLogRecord, store: &Store) -> Result<(), Problem> {
    let Some(id) = &call.call_id else {
        return Ok(());
    };

    let started_at = call.start_time.map_or(0, to_seconds);

    store.add_call(id, started_at, &call.encode_to_vec())?;

    Ok(())
}
