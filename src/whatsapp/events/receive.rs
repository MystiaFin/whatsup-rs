use std::error::Error;
use std::sync::Arc;

use iced::futures::SinkExt;
use iced::futures::channel::mpsc::Sender;
use whatsapp_rust::prelude::{Client, InboundMessage, Jid};
use whatsapp_rust::wacore_binary::JidExt;

use super::super::content::{self, Content};
use super::super::{Incoming, Update, media};
use super::Outcome;
use crate::store::{Kind, NewMessage, Status, Store};

pub async fn receive(
    inbound: &InboundMessage,
    client: &Arc<Client>,
    store: &Arc<Store>,
    updates: &Sender<Update>,
) -> Outcome {
    let source = &inbound.info.source;

    if source.chat.is_status_broadcast() || source.chat.is_newsletter() {
        return Ok(None);
    }

    link(&source.sender, source.sender_alt.as_ref(), client, store).await?;

    if !source.is_group {
        link(&source.chat, source.recipient_alt.as_ref(), client, store).await?;
    }

    let chat = source.chat.to_non_ad_string();
    let sender = source.sender.to_non_ad_string();
    let from_me = source.is_from_me;

    if !from_me {
        store.set_push_name(&sender, &inbound.info.push_name)?;
    }

    let shown = match content::read(&inbound.message) {
        Content::Show(shown) => shown,
        Content::Edit { id, text } => {
            store.edit_message(&chat, &id, &sender, from_me, &text)?;

            return Ok(Some(Update::ChatsChanged));
        }
        Content::Delete { id } => {
            store.delete_message(&chat, &id, &sender, from_me)?;

            return Ok(Some(Update::ChatsChanged));
        }
        Content::Nothing => return Ok(None),
    };

    let kind = shown.kind;
    let message = NewMessage {
        chat: chat.clone(),
        id: inbound.info.id.to_string(),
        sender: sender.clone(),
        from_me,
        text: shown.text,
        sent_at: inbound.info.timestamp.as_secs(),
        status: Status::Sent,
        kind,
        media: shown.media,
    };

    if !store.add_message(&message)? {
        return Ok(None);
    }

    let chat = store.resolve(&chat)?;

    if matches!(kind, Kind::Photo | Kind::Sticker) {
        fetch_media(client, store, updates, &chat, &message.id);
    }

    if from_me {
        return Ok(Some(Update::ChatsChanged));
    }

    store.add_unread(&chat)?;

    // messages from while the app was closed would all pop up at once
    if inbound.info.is_offline {
        return Ok(Some(Update::ChatsChanged));
    }

    let preview = content::preview(&message.text, kind);
    let body = if source.is_group {
        format!("{}: {preview}", store.display_name(&sender)?)
    } else {
        preview.to_string()
    };

    Ok(Some(Update::NewMessage(Incoming {
        title: store.chat_name(&chat)?,
        muted: store.is_muted(&chat, chrono::Utc::now().timestamp())?,
        body,
        chat,
    })))
}

/// Learns the phone number behind a private id, so one person stays one chat.
async fn link(
    id: &Jid,
    other_id: Option<&Jid>,
    client: &Client,
    store: &Store,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    if !id.is_lid() {
        return Ok(());
    }

    let lid = id.to_non_ad_string();

    if let Some(phone) = other_id.filter(|other| other.is_pn()) {
        store.link_ids(&lid, &phone.to_non_ad_string())?;

        return Ok(());
    }

    let is_known = store.resolve(&lid)? != lid;

    if is_known {
        return Ok(());
    }

    if let Some(entry) = client.get_lid_pn_entry(id).await? {
        let phone = Jid::pn(&*entry.phone_number);

        store.link_ids(&lid, &phone.to_non_ad_string())?;
    }

    Ok(())
}

fn fetch_media(
    client: &Arc<Client>,
    store: &Arc<Store>,
    updates: &Sender<Update>,
    chat: &str,
    id: &str,
) {
    let download = media::download_media(client.clone(), store.clone(), chat.into(), id.into());
    let mut updates = updates.clone();

    // a slow download must not hold back the next message
    tokio::spawn(async move {
        match download.await {
            Ok(_) => {
                let _ = updates.send(Update::ChatsChanged).await;
            }
            Err(error) => log::warn!("failed to download a file: {error}"),
        }
    });
}
