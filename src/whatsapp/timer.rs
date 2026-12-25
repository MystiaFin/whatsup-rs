use std::error::Error;
use std::time::Duration;

use whatsapp_rust::prelude::{Client, Jid, MessageExt, ProtoMessage, wa};
use whatsapp_rust::GroupMetadata;
use whatsapp_rust::wacore_binary::JidExt;

use super::content;
use crate::store::Store;

type Problem = Box<dyn Error + Send + Sync>;

const GROUP_ANSWER_LIMIT: Duration = Duration::from_secs(3);
const CHECK_EVERY: Duration = Duration::from_millis(200);

/*
 * how long a message sent now has to stay, in seconds, 0 for ever. whatsapp has no question
 * for the timer of a chat with one person, so the messages in it have to tell.
 * none when nothing does, then the message goes out without a timer
 */
pub async fn find_timer(
    client: &Client,
    store: &Store,
    chat: &str,
    // how long the phone may still need for an answer with older messages
    answer_wait: Duration,
) -> Result<Option<u32>, Problem> {
    if let Some(seconds) = store.timer(chat)? {
        return Ok(Some(seconds));
    }

    let id: Jid = chat.parse()?;

    if id.is_group() {
        return load_group_timer(client, store, &id).await;
    }

    let started = tokio::time::Instant::now();

    loop {
        if let Some(seconds) = learn_from_messages(store, chat)? {
            return Ok(Some(seconds));
        }

        if started.elapsed() >= answer_wait {
            return Ok(None);
        }

        tokio::time::sleep(CHECK_EVERY).await;
    }
}

async fn load_group_timer(
    client: &Client,
    store: &Store,
    group_id: &Jid,
) -> Result<Option<u32>, Problem> {
    let asked_at = chrono::Utc::now().timestamp();
    let groups = client.groups();
    let answer = tokio::time::timeout(GROUP_ANSWER_LIMIT, groups.fetch_metadata(group_id));

    let Ok(Ok(group)) = answer.await else {
        return Ok(None);
    };

    let seconds = read_group_timer(&group);

    store.set_timer(&group_id.to_non_ad_string(), seconds, asked_at)?;

    Ok(Some(seconds))
}

pub fn read_group_timer(group: &GroupMetadata) -> u32 {
    group
        .ephemeral
        .as_ref()
        .and_then(|settings| settings.expiration)
        .unwrap_or(0)
}

// the newest message that can carry a timer knows what was chosen
fn learn_from_messages(store: &Store, chat: &str) -> Result<Option<u32>, Problem> {
    for proto in store.newest_protos(chat)? {
        let Ok(message) = wa::Message::decode_from_slice(&proto) else {
            continue;
        };

        let timer = content::read_timer(&message);

        if timer.is_none() && !could_carry_timer(&message) {
            continue;
        }

        let seconds = timer.map_or(0, |timer| timer.seconds);
        let set_at = timer.and_then(|timer| timer.set_at).unwrap_or(0);

        store.set_timer(chat, seconds, set_at)?;

        return Ok(Some(seconds));
    }

    Ok(None)
}

// plain text has no place for a timer, whatsapp only uses it in chats without one
fn could_carry_timer(message: &wa::Message) -> bool {
    message.text_content().is_some() || message.context_info().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{ME, NewMessage};
    use std::path::Path;
    use whatsapp_rust::prelude::MessageBuilderExt;

    const FRIEND: &str = "1@s.whatsapp.net";

    fn open_store() -> Store {
        Store::open(Path::new(":memory:")).expect("failed to open store")
    }

    fn add(store: &Store, id: &str, sender: &str, sent_at: i64, message: &wa::Message) {
        store
            .add_message(&NewMessage {
                chat: FRIEND.into(),
                id: id.into(),
                sender: sender.into(),
                sent_at,
                proto: Some(message.encode_to_vec()),
                ..NewMessage::default()
            })
            .expect("failed to add");
    }

    fn with_timer(seconds: u32) -> wa::Message {
        let mut message = wa::Message::text("halo");
        message.set_ephemeral_expiration(seconds);

        message
    }

    #[test]
    fn the_newest_message_tells_the_timer() {
        let store = open_store();
        add(&store, "A", FRIEND, 10, &wa::Message::text("halo"));
        add(&store, "B", FRIEND, 20, &with_timer(60));

        assert_eq!(store.timer(FRIEND).unwrap(), None);
        assert_eq!(learn_from_messages(&store, FRIEND).unwrap(), Some(60));
        assert_eq!(store.timer(FRIEND).unwrap(), Some(60));
    }

    #[test]
    fn plain_text_means_that_messages_stay() {
        let store = open_store();
        add(&store, "A", FRIEND, 10, &with_timer(60));
        add(&store, "B", FRIEND, 20, &wa::Message::text("halo"));

        assert_eq!(learn_from_messages(&store, FRIEND).unwrap(), Some(0));
        assert_eq!(store.timer(FRIEND).unwrap(), Some(0));

        // a real choice still replaces this guess, no matter when it was made
        store.set_timer(FRIEND, 900, 5).unwrap();
        assert_eq!(store.timer(FRIEND).unwrap(), Some(900));
    }

    #[test]
    fn what_was_sent_from_here_without_knowing_proves_nothing() {
        let store = open_store();
        add(&store, "A", ME, 10, &wa::Message::text("halo"));

        let mut call = wa::Message::default();
        call.call_log_messsage =
            whatsapp_rust::prelude::MessageField::some(wa::message::CallLogMessage::default());
        add(&store, "B", FRIEND, 20, &call);

        assert_eq!(learn_from_messages(&store, FRIEND).unwrap(), None);
        assert_eq!(store.timer(FRIEND).unwrap(), None);
    }
}
