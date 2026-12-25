use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use whatsapp_rust::prelude::{Client, wa};

use super::content::{self, Content};
use super::message::{forwarded, load_original};
use super::send::{Problem, add_pending, deliver, finish, send_text, TextToSend};
use crate::paths;
use crate::store::{Original, Store};

pub struct Forward {
    pub from_chat: String,
    // oldest first
    pub ids: Vec<String>,
    pub to_chats: Vec<String>,
    // sent after the messages, empty for none
    pub note: String,
}

// one chat after the other, a problem with one does not stop the rest
pub async fn forward(
    client: Arc<Client>,
    store: Arc<Store>,
    forward: Forward,
) -> Result<(), String> {
    let mut last_problem = None;

    for to_chat in &forward.to_chats {
        for id in &forward.ids {
            let result = forward_one(&client, &store, &forward.from_chat, id, to_chat).await;

            if let Err(problem) = result {
                last_problem = Some(problem.to_string());
            }
        }

        if forward.note.is_empty() {
            continue;
        }

        let note = TextToSend {
            chat: to_chat.clone(),
            text: forward.note.clone(),
            answers: None,
        };

        if let Err(problem) = send_text(client.clone(), store.clone(), note, Duration::ZERO).await {
            last_problem = Some(problem);
        }
    }

    match last_problem {
        Some(problem) => Err(problem),
        None => Ok(()),
    }
}

async fn forward_one(
    client: &Client,
    store: &Store,
    from_chat: &str,
    id: &str,
    to_chat: &str,
) -> Result<(), Problem> {
    let original = load_original(store, from_chat, id)?;
    let message = forwarded(&original)?;
    let local_id = add_copy(store, to_chat, &message)?;

    copy_file(store, &original, to_chat, &local_id).await;

    let result = deliver(client, store, to_chat, &local_id, message, Duration::ZERO).await;

    finish(result, store, to_chat, &local_id)?;

    Ok(())
}

fn add_copy(store: &Store, to_chat: &str, message: &wa::Message) -> Result<String, Problem> {
    let Content::Show(shown) = content::read(message) else {
        return Err("This message cannot be forwarded".into());
    };

    let mut copy = content::to_store(message, shown, chrono::Utc::now().timestamp());
    copy.chat = String::from(to_chat);

    add_pending(store, copy)
}

// each message has a file of its own, so one can be deleted without the other
async fn copy_file(store: &Store, original: &Original, to_chat: &str, local_id: &str) {
    let Some(source) = original.media_path.as_deref().map(Path::new) else {
        return;
    };

    let extension = source
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("bin");
    let copy = paths::media_file(to_chat, local_id, extension);

    let copied = match tokio::fs::copy(source, &copy).await {
        Ok(_) => store
            .set_media_path(to_chat, local_id, &copy)
            .map_err(|error| error.to_string()),
        Err(error) => Err(error.to_string()),
    };

    // it can still be downloaded again
    if let Err(error) = copied {
        log::warn!("failed to copy the file of a forwarded message: {error}");
    }
}
