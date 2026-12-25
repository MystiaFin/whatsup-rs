use std::collections::HashMap;
use std::error::Error;
use std::sync::Arc;

use whatsapp_rust::Client;
use whatsapp_rust::prelude::Jid;
use whatsapp_rust::wacore_binary::JidExt;

use crate::store::Store;

type Problem = Box<dyn Error + Send + Sync>;

/// Clears the unread count here and tells WhatsApp, which follows the
/// read receipt setting of the account.
pub async fn mark_read(client: Arc<Client>, store: Arc<Store>, chat: String) -> Result<(), String> {
    mark_read_inner(&client, &store, &chat)
        .await
        .map_err(|error| error.to_string())
}

async fn mark_read_inner(client: &Client, store: &Store, chat: &str) -> Result<(), Problem> {
    let messages = store.unread_messages(chat)?;

    store.set_unread(chat, 0)?;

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
