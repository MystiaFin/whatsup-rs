use std::sync::Arc;

use iced::futures::SinkExt;
use iced::futures::channel::mpsc::Sender;
use whatsapp_rust::prelude::Event;
use whatsapp_rust::types::events::{EventHandler, EventInterest, EventKind, LazyHistorySync};

use super::super::Update;
use super::{Age, Problem, import_blocking, is_answer};
use crate::store::{HistoryPart, Store};

/*
 * the phone sends a part once and never again. it is written down before it waits behind
 * other events, so closing the app or a crash does not lose it
 */
pub struct PartKeeper(pub Arc<Store>);

impl EventHandler for PartKeeper {
    fn handle_event(&self, event: Arc<Event>) {
        if let Event::HistorySync(sync) = &*event
            && !is_answer(sync)
        {
            keep(sync, &self.0);
        }
    }

    fn interest(&self) -> EventInterest {
        EventInterest::of(&[EventKind::HistorySync])
    }
}

// returns its id, none when it could not be written
fn keep(sync: &LazyHistorySync, store: &Store) -> Option<i64> {
    let part = HistoryPart {
        sync_type: sync.sync_type(),
        size: sync.decompressed_size(),
        payload: sync.compressed_bytes().to_vec(),
    };

    match store.keep_history_part(&part) {
        Ok(id) => Some(id),
        Err(error) => {
            log::error!("failed to keep a part of the history: {error}");

            None
        }
    }
}

pub async fn import_part(
    sync: &LazyHistorySync,
    store: Arc<Store>,
    updates: &mut Sender<Update>,
) -> Result<Update, Problem> {
    let sync = sync.clone();
    let _ = updates.send(Update::HistoryStarted(sync.progress())).await;

    // an account that is about to be cleared waits until this is stored
    let _saving = store.hold_account(store.account().await).await?;
    let part_store = store.clone();

    let import = move || {
        let kept_id = keep(&sync, &part_store);

        import_and_forget(&sync, kept_id, Age::New, &part_store)
    };

    let is_complete = tokio::task::spawn_blocking(import).await?;

    Ok(Update::HistoryImported { is_complete })
}

// what was not finished when the app closed
pub async fn import_kept_parts(ids: Vec<i64>, store: Arc<Store>, mut updates: Sender<Update>) {
    let account = store.account().await;

    for id in ids {
        let Ok(_saving) = store.hold_account(account).await else {
            return;
        };

        let part = match store.history_part(id) {
            Ok(Some(part)) => part,
            Ok(None) => continue,
            Err(error) => {
                log::error!("failed to read a part of the history: {error}");
                continue;
            }
        };

        let part_store = store.clone();
        let import = move || {
            let sync =
                LazyHistorySync::new(part.payload.into(), part.size, part.sync_type, None, None);

            import_and_forget(&sync, Some(id), Age::Old, &part_store)
        };

        let is_complete = tokio::task::spawn_blocking(import).await.unwrap_or_else(|error| {
            log::error!("failed to finish a part of the history: {error}");

            false
        });

        // closing the app in between is no failure, so only this counts
        if !is_complete && let Err(error) = store.count_history_failure(id) {
            log::error!("failed to count a broken part of the history: {error}");
        }

        let _ = updates.send(Update::ChatsChanged).await;
    }
}

// returns whether everything is in the store now. if not, the part stays for the next start
fn import_and_forget(
    sync: &LazyHistorySync,
    kept_id: Option<i64>,
    age: Age,
    store: &Store,
) -> bool {
    match store.write_many(|| import_blocking(sync, age, store)) {
        Ok(0) => {}
        Ok(lost_count) => {
            log::error!("failed to store {lost_count} things from the history");
            return false;
        }
        Err(error) => {
            log::error!("failed to read a part of the history: {error}");
            return false;
        }
    }

    if let Some(id) = kept_id
        && let Err(error) = store.forget_history_part(id)
    {
        log::error!("failed to remove a finished part of the history: {error}");
    }

    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{Kind, NewMessage, OWN_NUMBER};
    use crate::whatsapp::account::link_number;
    use iced::futures::channel::mpsc;
    use std::path::Path;
    use wa::history_sync::HistorySyncType;
    use wa::web_message_info::StubType;
    use whatsapp_rust::prelude::{MessageBuilderExt, MessageField, ProtoMessage, wa};

    const FRIEND: &str = "1@s.whatsapp.net";

    // a zlib stream that is not made smaller
    fn pack(data: &[u8]) -> Vec<u8> {
        let length = u16::try_from(data.len()).expect("the test data is small");
        let (mut low, mut high) = (1_u32, 0_u32);

        for byte in data {
            low = (low + u32::from(*byte)) % 65521;
            high = (high + low) % 65521;
        }

        let mut packed = vec![0x78, 0x01, 0x01];
        packed.extend(length.to_le_bytes());
        packed.extend((!length).to_le_bytes());
        packed.extend(data);
        packed.extend((high << 16 | low).to_be_bytes());

        packed
    }

    fn sync_of(history: &wa::HistorySync) -> LazyHistorySync {
        let data = history.encode_to_vec();
        let sync_type = HistorySyncType::RECENT as i32;

        LazyHistorySync::new(pack(&data).into(), data.len(), sync_type, None, Some(50))
    }

    fn item(id: &str, message: Option<wa::Message>) -> wa::HistorySyncMsg {
        let mut key = wa::MessageKey::default();
        key.id = Some(id.into());

        let mut info = wa::WebMessageInfo::default();
        info.key = MessageField::some(key);
        info.message_timestamp = Some(10);

        match message {
            Some(message) => info.message = MessageField::some(message),
            None => info.message_stub_type = Some(StubType::GROUP_PARTICIPANT_ADD),
        }

        let mut item = wa::HistorySyncMsg::default();
        item.message = MessageField::some(info);

        item
    }

    fn sticker() -> wa::Message {
        let mut sticker = wa::message::StickerMessage::default();
        sticker.media_key = Some(vec![1; 32]);
        sticker.direct_path = Some("/v/sticker".into());
        sticker.file_enc_sha256 = Some(vec![2; 32]);
        sticker.file_sha256 = Some(vec![3; 32]);

        let mut message = wa::Message::default();
        message.sticker_message = MessageField::some(sticker);

        message
    }

    fn history() -> wa::HistorySync {
        let mut conversation = wa::Conversation::default();
        conversation.id = FRIEND.into();
        conversation.messages = vec![
            item("A", Some(wa::Message::text("halo"))),
            item("B", Some(sticker())),
            item("C", None),
        ];

        let mut recent = wa::StickerMetadata::default();
        recent.file_sha256 = Some(vec![3; 32]);

        let mut call = wa::CallLogRecord::default();
        call.call_id = Some("call".into());

        let mut history = wa::HistorySync::default();
        history.sync_type = HistorySyncType::RECENT;
        history.conversations.push(conversation);
        history.recent_stickers.push(recent);
        history.call_log_records.push(call);

        history
    }

    // what an earlier version stored of the same chat
    fn old_store() -> Arc<Store> {
        let store = Store::open(Path::new(":memory:")).expect("failed to open store");

        for (id, kind) in [("A", Kind::Text), ("B", Kind::Sticker)] {
            let message = NewMessage {
                chat: FRIEND.into(),
                id: id.into(),
                sender: FRIEND.into(),
                kind,
                sent_at: 10,
                ..NewMessage::default()
            };

            store.add_message(&message).expect("failed to add");
        }

        store.set_setting(OWN_NUMBER, "49").expect("failed to save");

        Arc::new(store)
    }

    #[tokio::test]
    async fn linking_the_same_number_again_completes_the_messages() {
        let store = old_store();
        assert_eq!(store.count_incomplete_messages(), 2);

        // not touched for the same number
        let is_other = link_number(&store, "49", Path::new("/nowhere")).await;
        assert!(!is_other.expect("failed to link"));

        let (mut updates, _inbox) = mpsc::channel(10);
        let update = import_part(&sync_of(&history()), store.clone(), &mut updates).await;
        let update = update.expect("failed to import");
        assert!(matches!(update, Update::HistoryImported { is_complete: true }));

        assert_eq!(store.count_incomplete_messages(), 0);
        assert_eq!(store.count_rows("messages"), 2);
        let sticker = store.media_source(FRIEND, "B").expect("failed to read");
        assert!(sticker.proto.is_some());

        for table in ["system_messages", "saved_stickers", "calls"] {
            assert_eq!(store.count_rows(table), 1, "{table}");
        }

        assert_eq!(store.count_rows("history_parts"), 0);
    }

    #[tokio::test]
    async fn a_part_that_was_cut_off_is_finished_with_the_next_start() {
        let store = old_store();
        let event = Event::HistorySync(Box::new(sync_of(&history())));
        PartKeeper(store.clone()).handle_event(Arc::new(event));

        let ids = store.unfinished_history_parts().expect("failed to read");
        assert_eq!(ids.len(), 1);

        let (updates, _inbox) = mpsc::channel(10);
        import_kept_parts(ids, store.clone(), updates).await;

        assert_eq!(store.count_incomplete_messages(), 0);
        assert_eq!(store.count_rows("history_parts"), 0);
    }

    #[tokio::test]
    async fn only_a_part_that_failed_is_given_up_and_never_deleted() {
        let store = old_store();
        let part = HistoryPart {
            sync_type: HistorySyncType::RECENT as i32,
            size: 100,
            payload: vec![1, 2, 3],
        };
        let id = store.keep_history_part(&part).expect("failed to keep");
        let read_waiting = || store.unfinished_history_parts().expect("failed to read");

        // the app was closed each time before the part was read to its end
        for _ in 0..5 {
            assert_eq!(read_waiting(), [id]);
            store.history_part(id).expect("failed to read");
        }

        for _ in 0..3 {
            let (updates, _inbox) = mpsc::channel(10);
            import_kept_parts(read_waiting(), store.clone(), updates).await;
        }

        assert!(read_waiting().is_empty());
        assert_eq!(store.count_rows("history_parts"), 1);
    }

    #[tokio::test]
    async fn a_broken_part_is_reported_and_kept() {
        let store = old_store();
        let sync = LazyHistorySync::new(vec![1, 2, 3].into(), 100, 3, None, None);
        let (mut updates, _inbox) = mpsc::channel(10);

        let update = import_part(&sync, store.clone(), &mut updates).await;
        let update = update.expect("a broken part is no reason to stop");

        assert!(matches!(update, Update::HistoryImported { is_complete: false }));
        assert_eq!(store.count_rows("history_parts"), 1);
    }
}
