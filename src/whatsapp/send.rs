use std::collections::HashMap;
use std::error::Error;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use whatsapp_rust::{Client, SendOptions, SendRequest};
use whatsapp_rust::download::MediaType;
use whatsapp_rust::media::{ImageOptions, image_message};
use whatsapp_rust::prelude::{Jid, MessageBuilderExt, ProtoMessage, wa};
use whatsapp_rust::upload::UploadOptions;
use whatsapp_rust::wacore_binary::JidExt;

use super::media::{self, PreparedImage};
use super::message::{Answered, answer, text_with_context};
use super::timer::find_timer;
use crate::paths;
use crate::store::{Kind, ME, Media, NewMessage, Status, Store};

pub(super) type Problem = Box<dyn Error + Send + Sync>;

static NEXT_LOCAL_ID: AtomicU64 = AtomicU64::new(0);

// puts the message in the chat right away, before whatsapp has it. returns its temporary id
pub(super) fn add_pending(store: &Store, message: NewMessage) -> Result<String, Problem> {
    let now = chrono::Utc::now();
    let count = NEXT_LOCAL_ID.fetch_add(1, Ordering::Relaxed);
    let id = format!("local-{}-{count}", now.timestamp_millis());

    store.add_message(&NewMessage {
        id: id.clone(),
        sender: String::from(ME),
        from_me: true,
        sent_at: now.timestamp(),
        status: Status::Sending,
        ..message
    })?;

    Ok(id)
}

pub(super) async fn deliver(
    client: &Client,
    store: &Store,
    chat: &str,
    local_id: &str,
    message: wa::Message,
    timer_wait: Duration,
) -> Result<(), Problem> {
    let to: Jid = chat.parse()?;
    let timer_seconds = find_timer(client, store, chat, timer_wait)
        .await?
        .filter(|seconds| *seconds > 0);
    let mut options = SendOptions::default();

    // without this the message would stay for ever in a chat where all others disappear
    if let Some(seconds) = timer_seconds {
        options = options.with_ephemeral_expiration(seconds);
    }

    let request = SendRequest::new(&to, message).with_options(options);
    let sent = client.send(request).await?;
    let proto = sent.message.encode_to_vec();

    store.finish_send(
        chat,
        local_id,
        sent.message_id.as_ref(),
        &proto,
        timer_seconds,
    )?;

    Ok(())
}

#[derive(Debug)]
pub struct TextToSend {
    pub chat: String,
    pub text: String,
    pub answers: Option<MessagePlace>,
}

// the message that is answered can be in another chat
#[derive(Debug, Clone, PartialEq)]
pub struct MessagePlace {
    pub chat: String,
    pub id: String,
}

pub async fn send_text(
    client: Arc<Client>,
    store: Arc<Store>,
    outgoing: TextToSend,
    timer_wait: Duration,
) -> Result<(), String> {
    let TextToSend {
        chat,
        text,
        answers,
    } = outgoing;

    let mut pending = NewMessage {
        chat: chat.clone(),
        text: text.clone(),
        ..NewMessage::default()
    };

    let message = match answers {
        Some(answered) => {
            let answered = read_answered(&client, &store, &answered, &chat)
                .map_err(|error| error.to_string())?;

            pending.quote = Some(answered.quote);

            text_with_context(text, answered.context)
        }
        None => wa::Message::text(text),
    };

    let local_id = add_pending(&store, pending).map_err(|error| error.to_string())?;
    let result = deliver(&client, &store, &chat, &local_id, message, timer_wait).await;

    finish(result, &store, &chat, &local_id)
}

fn read_answered(
    client: &Client,
    store: &Store,
    answered: &MessagePlace,
    to_chat: &str,
) -> Result<Answered, Problem> {
    answer(client, store, &answered.chat, &answered.id, &to_chat.parse()?)
}

pub async fn send_image(
    client: Arc<Client>,
    store: Arc<Store>,
    chat: String,
    path: PathBuf,
    timer_wait: Duration,
) -> Result<(), String> {
    let account = store.account().await;
    let prepared = tokio::task::spawn_blocking(move || media::prepare_image(path))
        .await
        .map_err(|error| error.to_string())??;

    let media = Media {
        proto: None,
        width: Some(prepared.width),
        height: Some(prepared.height),
    };

    let saving = store.hold_account(account).await?;
    let pending = NewMessage {
        chat: chat.clone(),
        kind: Kind::Photo,
        media: Some(media),
        ..NewMessage::default()
    };
    let local_id = add_pending(&store, pending).map_err(|error| error.to_string())?;
    let saved = save_photo(&store, &chat, &local_id, &prepared).await;
    drop(saving);

    let result = match saved {
        Ok(()) => upload_and_deliver(&client, &store, &chat, &local_id, prepared, timer_wait).await,
        Err(error) => Err(error),
    };

    finish(result, &store, &chat, &local_id)
}

async fn save_photo(
    store: &Store,
    chat: &str,
    local_id: &str,
    prepared: &PreparedImage,
) -> Result<(), Problem> {
    let path = paths::media_file(chat, local_id, "jpg");
    tokio::fs::write(&path, &prepared.jpeg).await?;
    store.set_media_path(chat, local_id, &path)?;

    Ok(())
}

async fn upload_and_deliver(
    client: &Client,
    store: &Store,
    chat: &str,
    local_id: &str,
    prepared: PreparedImage,
    timer_wait: Duration,
) -> Result<(), Problem> {
    let upload = client
        .upload(prepared.jpeg, MediaType::Image, UploadOptions::new())
        .await?;

    let options = ImageOptions::default()
        .with_mimetype("image/jpeg")
        .with_jpeg_thumbnail(prepared.thumbnail);
    let mut message = image_message(upload, options);

    // without a size the receiving phone shows a square placeholder
    if let Some(image) = message.image_message.as_option_mut() {
        image.width = Some(prepared.width);
        image.height = Some(prepared.height);
    }

    deliver(client, store, chat, local_id, message, timer_wait).await
}

pub(super) fn finish(
    result: Result<(), Problem>,
    store: &Store,
    chat: &str,
    local_id: &str,
) -> Result<(), String> {
    let Err(error) = result else {
        return Ok(());
    };

    if let Err(store_error) = store.fail_send(chat, local_id) {
        log::error!("failed to mark a message as failed: {store_error}");
    }

    Err(error.to_string())
}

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
