use std::error::Error;
use std::sync::Arc;

use whatsapp_rust::prelude::wa;
use whatsapp_rust::types::events::LazyHistorySync;

use super::Update;
use super::content::{self, Content};
use crate::store::{NewMessage, Status, Store};

type Problem = Box<dyn Error + Send + Sync>;

pub async fn import(sync: &LazyHistorySync, store: Arc<Store>) -> Result<Option<Update>, Problem> {
    let sync = sync.clone();

    // unpacking thousands of messages would freeze the async threads
    tokio::task::spawn_blocking(move || import_blocking(&sync, &store)).await??;

    Ok(Some(Update::ChatsChanged))
}

fn import_blocking(sync: &LazyHistorySync, store: &Store) -> Result<(), Problem> {
    let mut stream = sync.stream();

    while let Some(conversation) = stream.next_conversation()? {
        import_conversation(&conversation, store)?;
    }

    let rest = stream.remainder()?;

    for link in &rest.phone_number_to_lid_mappings {
        if let (Some(lid), Some(phone)) = (&link.lid_jid, &link.pn_jid) {
            store.link_ids(lid, phone)?;
        }
    }

    for name in &rest.pushnames {
        if let (Some(id), Some(name)) = (&name.id, &name.pushname) {
            store.set_push_name(id, name)?;
        }
    }

    Ok(())
}

fn import_conversation(conversation: &wa::Conversation, store: &Store) -> Result<(), Problem> {
    let chat = &conversation.id;
    let is_chat = ["@s.whatsapp.net", "@g.us", "@lid"]
        .iter()
        .any(|server| chat.ends_with(server));

    if !is_chat {
        return Ok(());
    }

    if chat.ends_with("@lid")
        && let Some(phone) = &conversation.pn_jid
    {
        store.link_ids(chat, phone)?;
    }

    if let Some(name) = &conversation.name {
        store.set_chat_name(chat, name)?;
    }

    if let Some(unread) = conversation.unread_count {
        store.set_unread(chat, unread)?;
    }

    if let Some(mute_end) = conversation.mute_end_time {
        store.set_muted_until(chat, mute_end_seconds(mute_end))?;
    }

    for item in &conversation.messages {
        if let Some(message) = item.message.as_option() {
            import_message(chat, message, store)?;
        }
    }

    Ok(())
}

/// History mixes seconds and milliseconds, and marks "forever" as -1.
fn mute_end_seconds(mute_end: u64) -> i64 {
    const FIRST_MILLISECOND_VALUE: i64 = 100_000_000_000;

    let Ok(end) = i64::try_from(mute_end) else {
        return i64::MAX;
    };

    if end >= FIRST_MILLISECOND_VALUE {
        return end / 1000;
    }

    end
}

fn import_message(chat: &str, info: &wa::WebMessageInfo, store: &Store) -> Result<(), Problem> {
    let (Some(key), Some(message)) = (info.key.as_option(), info.message.as_option()) else {
        return Ok(());
    };

    let Some(id) = &key.id else {
        return Ok(());
    };

    // history already holds the final text, so edits and deletes add nothing
    let Content::Show(shown) = content::read(message) else {
        return Ok(());
    };

    let sender = key
        .participant
        .as_deref()
        .or(info.participant.as_deref())
        .unwrap_or(chat);

    let from_me = key.from_me == Some(true);

    if !from_me && let Some(name) = &info.push_name {
        store.set_push_name(sender, name)?;
    }

    let sent_at = info.message_timestamp.unwrap_or(0);

    store.add_message(&NewMessage {
        chat: chat.to_string(),
        id: id.clone(),
        sender: sender.to_string(),
        from_me,
        text: shown.text,
        sent_at: i64::try_from(sent_at).unwrap_or(0),
        status: read_status(info),
        kind: shown.kind,
        media: shown.media,
    })?;

    Ok(())
}

fn read_status(info: &wa::WebMessageInfo) -> Status {
    use wa::web_message_info::Status as Known;

    let status = info.status.as_ref();

    if status == Some(&Known::READ) || status == Some(&Known::PLAYED) {
        return Status::Read;
    }

    if status == Some(&Known::DELIVERY_ACK) {
        return Status::Delivered;
    }

    Status::Sent
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mute_times_end_up_in_seconds() {
        assert_eq!(mute_end_seconds(0), 0);
        assert_eq!(mute_end_seconds(1_800_000_000), 1_800_000_000);
        assert_eq!(mute_end_seconds(1_800_000_000_000), 1_800_000_000);
        assert_eq!(mute_end_seconds(u64::MAX), i64::MAX);
    }
}
