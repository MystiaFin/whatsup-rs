use std::collections::HashMap;
use std::error::Error;
use std::sync::Arc;

use whatsapp_rust::Client;
use whatsapp_rust::prelude::Jid;
use whatsapp_rust::wacore_binary::JidExt;

use super::message::load_original;
use crate::store::{Store, UnreadMessage};

type Problem = Box<dyn Error + Send + Sync>;

/// Clears the unread count here and tells WhatsApp, which follows the
/// read receipt setting of the account.
pub async fn mark_read(client: Arc<Client>, store: Arc<Store>, chat: String) {
    if let Err(error) = mark_read_inner(&client, &store, &chat).await {
        log::warn!("failed to mark a chat as read: {error}");
    }
}

// tells the sender that a voice message was heard, as far as the account allows it
pub async fn mark_played(client: Arc<Client>, store: Arc<Store>, chat: String, id: String) {
    if let Err(error) = mark_played_inner(&client, &store, &chat, &id).await {
        log::warn!("failed to mark a voice message as played: {error}");
    }
}

async fn mark_played_inner(
    client: &Client,
    store: &Store,
    chat: &str,
    id: &str,
) -> Result<(), Problem> {
    let target = load_original(store, chat, id)?.target;
    let address: Jid = target.address.parse()?;
    let sender: Jid = target.sender.parse()?;

    // only groups need to know whose message it was
    let author = address.is_group().then_some(&sender);

    client.mark_as_played(&address, author, &[id]).await?;

    Ok(())
}

async fn mark_read_inner(client: &Client, store: &Store, chat: &str) -> Result<(), Problem> {
    let messages = store.unread_messages(chat)?;
    let count = u32::try_from(messages.len())?;

    store.set_unread(chat, 0)?;

    let sent = send_receipts(client, messages).await;

    // they count as unread again, so the next connection tries it once more
    if sent.is_err() {
        store.restore_unread(chat, count)?;
    }

    sent
}

async fn send_receipts(client: &Client, messages: Vec<UnreadMessage>) -> Result<(), Problem> {
    // one receipt per author, a separate one per message would be a burst of traffic
    let mut ids_by_author: HashMap<(String, String), Vec<String>> = HashMap::new();

    for message in messages {
        ids_by_author
            .entry((message.address, message.sender))
            .or_default()
            .push(message.id);
    }

    for ((address, sender), ids) in ids_by_author {
        let address: Jid = address.parse()?;
        let sender: Jid = sender.parse()?;
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();

        // only groups need to know whose message was read
        let author = address.is_group().then_some(&sender);

        client.mark_as_read(&address, author, &ids).await?;
    }

    Ok(())
}
