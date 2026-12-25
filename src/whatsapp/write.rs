use std::error::Error;
use std::path::Path;
use std::sync::Arc;

use whatsapp_rust::prelude::{MessageBuilderExt, MessageField, wa};
use whatsapp_rust::wacore::request::RequestUtils;

use super::content::{self, Content};
use super::media::PreparedImage;
use super::message::{answer, text_with_context};
use crate::paths;
use crate::store::{ME, NewMessage, Quote, Status, Store};

pub(super) type Problem = Box<dyn Error + Send + Sync>;

/*
 * a new message is only written into the store here, with everything that is needed to
 * send it. outbox.rs sends it as soon as there is a connection, also after a restart
 */
#[derive(Debug)]
pub struct TextToSend {
    pub chat: String,
    pub text: String,
    pub answers: Option<MessagePlace>,
}

pub struct PhotoToSend {
    pub chat: String,
    pub photo: PreparedImage,
    // empty for none
    pub caption: String,
    pub answers: Option<MessagePlace>,
}

// the message that is answered can be in another chat
#[derive(Debug, Clone, PartialEq)]
pub struct MessagePlace {
    pub chat: String,
    pub id: String,
}

pub fn write_text(store: &Store, outgoing: TextToSend) -> Result<(), Problem> {
    let TextToSend {
        chat,
        text,
        answers,
    } = outgoing;

    let Some(answered) = answers else {
        add_unsent(store, &chat, &wa::Message::text(text), None)?;

        return Ok(());
    };

    let answered = answer(store, &answered.chat, &answered.id, &chat.parse()?)?;
    let message = text_with_context(text, answered.context);

    add_unsent(store, &chat, &message, Some(answered.quote))?;

    Ok(())
}

// the account is the one that was linked when the photo was chosen
pub async fn write_photo(
    store: Arc<Store>,
    account: u64,
    outgoing: PhotoToSend,
) -> Result<(), String> {
    let _account = store.hold_account(account).await?;

    write_photo_inner(&store, outgoing)
        .await
        .map_err(|error| error.to_string())
}

async fn write_photo_inner(store: &Store, outgoing: PhotoToSend) -> Result<(), Problem> {
    let PhotoToSend {
        chat,
        photo,
        caption,
        answers,
    } = outgoing;

    // where the file is follows with the upload
    let mut image = wa::message::ImageMessage::default();
    image.mimetype = Some(String::from("image/jpeg"));
    image.jpeg_thumbnail = Some(photo.thumbnail);
    // without a size the receiving phone shows a square placeholder
    image.width = Some(photo.width);
    image.height = Some(photo.height);
    image.caption = (!caption.is_empty()).then_some(caption);

    let mut quote = None;

    if let Some(answered) = answers {
        let answered = answer(store, &answered.chat, &answered.id, &chat.parse()?)?;

        image.context_info = MessageField::some(answered.context);
        quote = Some(answered.quote);
    }

    let mut message = wa::Message::default();
    message.image_message = MessageField::some(image);

    // the file comes first, a message without it could never be sent
    let id = new_id();
    let path = paths::media_file(&chat, &id, "jpg");
    tokio::fs::write(&path, &photo.jpeg).await?;

    let added = add_with_id(store, &chat, &id, &message, quote, Some(&path));

    if added.is_err() {
        let _ = tokio::fs::remove_file(&path).await;
    }

    added
}

// returns the id of the new message
pub(super) fn add_unsent(
    store: &Store,
    chat: &str,
    message: &wa::Message,
    quote: Option<Quote>,
) -> Result<String, Problem> {
    let id = new_id();
    add_with_id(store, chat, &id, message, quote, None)?;

    Ok(id)
}

fn add_with_id(
    store: &Store,
    chat: &str,
    id: &str,
    message: &wa::Message,
    quote: Option<Quote>,
    file: Option<&Path>,
) -> Result<(), Problem> {
    let Content::Show(shown) = content::read(message) else {
        return Err("This message cannot be sent".into());
    };

    let now = chrono::Utc::now().timestamp();
    let content = content::to_store(message, shown, now);

    store.add_message(&NewMessage {
        chat: String::from(chat),
        id: String::from(id),
        sender: String::from(ME),
        from_me: true,
        status: Status::Sending,
        // the one that is read from the message does not know who i am
        quote: quote.or(content.quote),
        // the time only runs once it is sent
        expires_at: None,
        ..content
    })?;

    if let Some(file) = file {
        store.set_media_path(chat, id, file)?;
    }

    Ok(())
}

fn new_id() -> String {
    RequestUtils::message_id_at(None, chrono::Utc::now().timestamp().unsigned_abs())
}
