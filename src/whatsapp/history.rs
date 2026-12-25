use std::error::Error;
use std::sync::Arc;

use whatsapp_rust::MessageId;
use whatsapp_rust::prelude::{Client, Jid, wa};
use whatsapp_rust::types::events::LazyHistorySync;
use wa::history_sync::HistorySyncType;

use super::Update;
use super::content::{self, Content, Timer, to_seconds};
use crate::store::{DELETED, HistoryAnchor, Kind, ME, NewMessage, Seen, Status, Store};

type Problem = Box<dyn Error + Send + Sync>;

pub async fn import(sync: &LazyHistorySync, store: Arc<Store>) -> Result<Option<Update>, Problem> {
    let sync = sync.clone();

    let is_answer = sync.sync_type() == HistorySyncType::ON_DEMAND as i32;
    let request_id = sync.peer_data_request_session_id().map(String::from);

    // unpacking thousands of messages would freeze the async threads
    tokio::task::spawn_blocking(move || import_blocking(&sync, is_answer, &store)).await??;

    let update = match request_id {
        Some(id) if is_answer => Update::HistoryAnswered(id),
        _ => Update::ChatsChanged,
    };

    Ok(Some(update))
}

// asks the phone for messages before this one. the answer arrives as a history sync
pub async fn request_history(
    client: Arc<Client>,
    anchor: HistoryAnchor,
    message_count: u32,
    request_id: MessageId,
) -> Result<(), String> {
    let chat: Jid = anchor
        .address
        .parse()
        .map_err(|_| String::from("the chat has no valid address"))?;
    let count = i32::try_from(message_count).unwrap_or(i32::MAX);

    client
        .fetch_message_history_with_id(
            &chat,
            &anchor.id,
            anchor.from_me,
            anchor.sent_at * 1000,
            count,
            &request_id,
        )
        .await
        .map_err(|error| error.to_string())
}

fn import_blocking(sync: &LazyHistorySync, is_answer: bool, store: &Store) -> Result<(), Problem> {
    let mut stream = sync.stream();

    while let Some(conversation) = stream.next_conversation()? {
        if !is_chat(&conversation.id) {
            continue;
        }

        // an answer brings old messages, what it says about the chat can be out of date
        if !is_answer {
            import_chat_facts(&conversation, store)?;
        }

        import_timer(&conversation, store)?;
        import_messages(&conversation, store)?;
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

fn is_chat(id: &str) -> bool {
    ["@s.whatsapp.net", "@g.us", "@lid"]
        .iter()
        .any(|server| id.ends_with(server))
}

fn import_chat_facts(conversation: &wa::Conversation, store: &Store) -> Result<(), Problem> {
    let chat = &conversation.id;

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

    if let Some(pinned_at) = conversation.pinned {
        store.set_pinned(chat, pinned_at.into())?;
    }

    if let Some(is_archived) = conversation.archived {
        store.set_archived(chat, is_archived)?;
    }

    if let Some(is_marked) = conversation.marked_as_unread {
        store.set_marked_unread(chat, is_marked)?;
    }

    if let Some(mentions) = conversation.unread_mention_count {
        store.set_mentions(chat, mentions)?;
    }

    Ok(())
}

// also taken from an answer, because the store keeps the newest choice
fn import_timer(conversation: &wa::Conversation, store: &Store) -> Result<(), Problem> {
    let Some(timer_seconds) = conversation.ephemeral_expiration else {
        return Ok(());
    };

    let set_at = conversation
        .ephemeral_setting_timestamp
        .map_or(0, to_seconds);

    store.set_timer(&conversation.id, timer_seconds, set_at)?;

    Ok(())
}

fn import_messages(conversation: &wa::Conversation, store: &Store) -> Result<(), Problem> {
    for item in &conversation.messages {
        if let Some(message) = item.message.as_option() {
            import_message(&conversation.id, message, store)?;
        }
    }

    Ok(())
}

// marks "forever" as -1
fn mute_end_seconds(mute_end: u64) -> i64 {
    i64::try_from(mute_end).map_or(i64::MAX, to_seconds)
}

fn import_message(chat: &str, info: &wa::WebMessageInfo, store: &Store) -> Result<(), Problem> {
    let Some(key) = info.key.as_option() else {
        return Ok(());
    };

    let Some(id) = &key.id else {
        return Ok(());
    };

    let sent_at = i64::try_from(info.message_timestamp.unwrap_or(0)).unwrap_or(0);

    let is_group = chat.ends_with("@g.us");

    // for a group the server knows it better
    if !is_group && let Some(timer) = read_timer_change(info) {
        store.set_timer(chat, timer.seconds, timer.set_at.unwrap_or(sent_at))?;
    }

    let Some(message) = read_message(info, sent_at) else {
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

    store.add_message(&NewMessage {
        chat: String::from(chat),
        id: id.clone(),
        sender: String::from(sender),
        from_me,
        status: read_status(info),
        is_starred: info.starred == Some(true),
        ..message
    })?;

    for reaction in &info.reactions {
        import_reaction(chat, id, reaction, store)?;
    }

    for receipt in &info.user_receipt {
        let seen = Seen {
            delivered_at: receipt.receipt_timestamp.map(to_seconds),
            read_at: receipt.read_timestamp.map(to_seconds),
            played_at: receipt.played_timestamp.map(to_seconds),
        };

        store.add_receipt(chat, id, &receipt.user_jid, seen)?;
    }

    if let Some(pin) = info.pin_in_chat.as_option() {
        import_pin(chat, id, pin, store)?;
    }

    Ok(())
}

// history has it as a message or as a note without one, none for any other message
fn read_timer_change(info: &wa::WebMessageInfo) -> Option<Timer> {
    use wa::web_message_info::StubType;

    if info.message_stub_type == Some(StubType::CHANGE_EPHEMERAL_SETTING) {
        let seconds = info.message_stub_parameters.first()?.parse().ok()?;

        return Some(Timer {
            seconds,
            set_at: None,
        });
    }

    match content::read(info.message.as_option()?) {
        Content::Timer(timer) => Some(timer),
        _ => None,
    }
}

// what the message itself says, none for things without a bubble
fn read_message(info: &wa::WebMessageInfo, sent_at: i64) -> Option<NewMessage> {
    let Some(message) = info.message.as_option() else {
        return read_placeholder(info, sent_at);
    };

    // history already holds the final text, so edits and deletes add nothing
    let Content::Show(shown) = content::read(message) else {
        return None;
    };

    let mut stored = content::to_store(message, shown, sent_at);

    let is_kept = info
        .keep_in_chat
        .as_option()
        .is_some_and(|keep| keep.keep_type == Some(wa::KeepType::KEEP_FOR_ALL));

    if is_kept {
        stored.expires_at = None;
    } else if let Some(expires_at) = read_expiry(info) {
        stored.expires_at = Some(expires_at);
    }

    Some(stored)
}

fn read_placeholder(info: &wa::WebMessageInfo, sent_at: i64) -> Option<NewMessage> {
    use wa::web_message_info::StubType;

    let (kind, text) = match info.message_stub_type {
        Some(StubType::REVOKE) => (Kind::Text, DELETED),
        Some(StubType::CIPHERTEXT) => (Kind::Waiting, ""),
        _ => return None,
    };

    Some(NewMessage {
        kind,
        text: String::from(text),
        sent_at,
        ..NewMessage::default()
    })
}

// the time starts when a message arrives, which can be long after it was sent
fn read_expiry(info: &wa::WebMessageInfo) -> Option<i64> {
    let duration_seconds = info.ephemeral_duration.filter(|seconds| *seconds > 0)?;
    let started_at = i64::try_from(info.ephemeral_start_timestamp?).ok()?;

    Some(to_seconds(started_at) + i64::from(duration_seconds))
}

fn import_reaction(
    chat: &str,
    message_id: &str,
    reaction: &wa::Reaction,
    store: &Store,
) -> Result<(), Problem> {
    let (Some(key), Some(emoji)) = (reaction.key.as_option(), &reaction.text) else {
        return Ok(());
    };

    let sender = if key.from_me == Some(true) {
        ME
    } else {
        key.participant.as_deref().unwrap_or(chat)
    };

    store.set_reaction(chat, message_id, sender, emoji)?;

    Ok(())
}

fn import_pin(
    chat: &str,
    message_id: &str,
    pin: &wa::PinInChat,
    store: &Store,
) -> Result<(), Problem> {
    if pin.r#type != Some(wa::pin_in_chat::Type::PIN_FOR_ALL) {
        return Ok(());
    }

    let Some(pinned_at) = pin.sender_timestamp_ms else {
        return Ok(());
    };

    let duration_seconds = pin
        .message_add_on_context_info
        .as_option()
        .and_then(|context| context.message_add_on_duration_in_secs)
        .map_or(content::USUAL_PIN_SECONDS, i64::from);

    let target_id = pin.key.as_option().and_then(|key| key.id.as_deref());
    let pinned_until = to_seconds(pinned_at) + duration_seconds;

    store.set_pinned_until(chat, target_id.unwrap_or(message_id), pinned_until)?;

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
    use std::path::Path;
    use whatsapp_rust::prelude::{MessageBuilderExt, MessageField};

    #[test]
    fn mute_times_end_up_in_seconds() {
        assert_eq!(mute_end_seconds(0), 0);
        assert_eq!(mute_end_seconds(1_800_000_000_000), 1_800_000_000);
        assert_eq!(mute_end_seconds(u64::MAX), i64::MAX);
    }

    const FRIEND: &str = "1@s.whatsapp.net";
    const DAY: u32 = 24 * 60 * 60;

    fn key(id: &str) -> wa::MessageKey {
        let mut key = wa::MessageKey::default();
        key.id = Some(id.into());

        key
    }

    fn conversation(message: wa::WebMessageInfo) -> wa::Conversation {
        let mut item = wa::HistorySyncMsg::default();
        item.message = MessageField::some(message);

        let mut conversation = wa::Conversation::default();
        conversation.id = FRIEND.into();
        conversation.messages.push(item);

        conversation
    }

    fn open_store() -> Store {
        Store::open(Path::new(":memory:")).expect("failed to open store")
    }

    #[test]
    fn history_brings_what_belongs_to_a_message() {
        let mut reaction_key = key("R");
        reaction_key.from_me = Some(true);
        let mut reaction = wa::Reaction::default();
        reaction.key = MessageField::some(reaction_key);
        reaction.text = Some("👍".into());

        let mut info = wa::WebMessageInfo::default();
        info.key = MessageField::some(key("A"));
        info.message = MessageField::some(wa::Message::text("halo"));
        info.message_timestamp = Some(100);
        info.starred = Some(true);
        info.reactions.push(reaction);
        info.ephemeral_start_timestamp = Some(200);
        info.ephemeral_duration = Some(60);

        let store = open_store();
        import_messages(&conversation(info), &store).expect("failed to import");

        let messages = store.messages(FRIEND, 10, None).expect("failed to read");
        assert_eq!(messages[0].text, "halo");
        assert!(messages[0].is_starred);
        assert_eq!(messages[0].reactions[0].emoji, "👍");

        // it counts from the start of the timer, not from when it was sent
        assert_eq!(store.remove_expired(259).expect("failed to remove"), 0);
        assert_eq!(store.remove_expired(260).expect("failed to remove"), 1);
    }

    #[test]
    fn history_brings_what_belongs_to_a_chat() {
        let mut info = wa::WebMessageInfo::default();
        info.key = MessageField::some(key("A"));
        info.message = MessageField::some(wa::Message::text("halo"));

        let mut conversation = conversation(info);
        conversation.archived = Some(true);
        conversation.pinned = Some(5);
        conversation.unread_count = Some(3);
        conversation.unread_mention_count = Some(1);
        conversation.marked_as_unread = Some(true);
        conversation.ephemeral_expiration = Some(DAY);

        let store = open_store();
        import_chat_facts(&conversation, &store).expect("failed to import");
        import_timer(&conversation, &store).expect("failed to import");
        import_messages(&conversation, &store).expect("failed to import");

        let chat = &store.chats().expect("failed to read")[0];
        assert!(chat.is_archived && chat.is_pinned && chat.is_marked_unread);
        assert_eq!((chat.unread, chat.mentions), (3, 1));
        assert_eq!(store.timer(FRIEND).expect("failed to read"), Some(DAY));
    }

    #[test]
    fn history_brings_the_change_of_a_timer() {
        let mut info = wa::WebMessageInfo::default();
        info.key = MessageField::some(key("A"));
        info.message_timestamp = Some(100);
        info.message_stub_type = Some(wa::web_message_info::StubType::CHANGE_EPHEMERAL_SETTING);
        info.message_stub_parameters.push(DAY.to_string());

        let store = open_store();
        import_messages(&conversation(info), &store).expect("failed to import");

        assert_eq!(store.timer(FRIEND).expect("failed to read"), Some(DAY));
    }

    #[test]
    fn deleted_and_encrypted_messages_leave_a_trace() {
        use wa::web_message_info::StubType;

        let store = open_store();

        for (id, stub_type) in [("A", StubType::REVOKE), ("B", StubType::CIPHERTEXT)] {
            let mut info = wa::WebMessageInfo::default();
            info.key = MessageField::some(key(id));
            info.message_stub_type = Some(stub_type);

            import_messages(&conversation(info), &store).expect("failed to import");
        }

        let messages = store.messages(FRIEND, 10, None).expect("failed to read");
        assert!(messages[0].is_deleted());
        assert_eq!(messages[1].kind, Kind::Waiting);
    }
}
