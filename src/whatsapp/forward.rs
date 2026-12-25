use std::path::Path;
use std::sync::Arc;

use super::message::{forwarded, load_original};
use super::write::{Problem, TextToSend, add_unsent, write_text};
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

// writes them down, outbox.rs sends them. a problem with one does not stop the rest
pub async fn forward(store: Arc<Store>, forward: Forward) -> Result<(), String> {
    let mut last_problem = None;

    for to_chat in &forward.to_chats {
        for id in &forward.ids {
            if let Err(problem) = copy_message(&store, &forward.from_chat, id, to_chat).await {
                last_problem = Some(problem);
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

        if let Err(problem) = write_text(&store, note) {
            last_problem = Some(problem);
        }
    }

    match last_problem {
        Some(problem) => Err(problem.to_string()),
        None => Ok(()),
    }
}

async fn copy_message(
    store: &Store,
    from_chat: &str,
    id: &str,
    to_chat: &str,
) -> Result<(), Problem> {
    let original = load_original(store, from_chat, id)?;
    let message = forwarded(&original)?;
    let copy_id = add_unsent(store, to_chat, &message, None)?;

    copy_file(store, &original, to_chat, &copy_id).await;

    Ok(())
}

// each message has a file of its own, so one can be deleted without the other
async fn copy_file(store: &Store, original: &Original, to_chat: &str, copy_id: &str) {
    let Some(source) = original.media_path.as_deref().map(Path::new) else {
        return;
    };

    let extension = source
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("bin");
    let copy = paths::media_file(to_chat, copy_id, extension);

    let copied = match tokio::fs::copy(source, &copy).await {
        Ok(_) => store
            .set_media_path(to_chat, copy_id, &copy)
            .map_err(|error| error.to_string()),
        Err(error) => Err(error.to_string()),
    };

    // it can still be downloaded again
    if let Err(error) = copied {
        log::warn!("failed to copy the file of a forwarded message: {error}");
    }
}
