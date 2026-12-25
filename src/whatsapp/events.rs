use std::error::Error;
use std::sync::Arc;

use iced::futures::SinkExt;
use iced::futures::channel::mpsc::Sender;
use whatsapp_rust::prelude::{Client, Event, InboundMessage, Jid};
use whatsapp_rust::types::events::Receipt;
use whatsapp_rust::types::presence::ReceiptType;
use whatsapp_rust::wacore_binary::JidExt;

use super::avatar::forget_avatar;
use super::content::{self, Content};
use super::{Incoming, Update, history, media};
use crate::store::{Kind, NewMessage, Status, Store};

type Outcome = Result<Option<Update>, Box<dyn Error + Send + Sync>>;

pub async fn handle(
    event: Arc<Event>,
    client: Arc<Client>,
    store: Arc<Store>,
    mut updates: Sender<Update>,
) {
    let outcome = match &*event {
        Event::Messages(batch) => {
            for message in batch.iter() {
                let outcome = receive(message, &client, &store, &updates).await;
                report(outcome, &mut updates).await;
            }

            return;
        }
        Event::HistorySync(sync) => history::import(sync, store).await,
        Event::Connected(_) => {
            load_group_names(client, store, updates.clone());

            Ok(Some(Update::Connected))
        }
        other => apply(other, &store),
    };

    report(outcome, &mut updates).await;
}

async fn report(outcome: Outcome, updates: &mut Sender<Update>) {
    match outcome {
        Ok(Some(update)) => {
            let _ = updates.send(update).await;
        }
        Ok(None) => {}
        Err(error) => log::error!("failed to handle an event: {error}"),
    }
}

/// Events that need no network and no waiting.
fn apply(event: &Event, store: &Store) -> Outcome {
    let update = match event {
        Event::PairingQrCode(qr) => Update::QrCode(qr.code.clone()),
        Event::PairSuccess(_) => Update::Paired,
        Event::Disconnected(_) => Update::Disconnected,

        Event::PairError(_) => Update::Stopped("Linking failed.".into()),
        Event::PairingQrCodesExhausted(_) => Update::Stopped("The QR code expired.".into()),
        Event::LoggedOut(_) => Update::Stopped("This device was unlinked.".into()),
        Event::StreamReplaced(_) => {
            Update::Stopped("This session was opened somewhere else.".into())
        }
        Event::ClientOutdated(_) => {
            Update::Stopped("WhatsApp rejected this version, whatsapp-rust needs an update.".into())
        }
        Event::TemporaryBan(ban) => {
            let hours = ban.expire.as_secs().div_ceil(3600);

            Update::Stopped(format!(
                "WhatsApp banned this account for about {hours} hours. Stop using wa-iced with it."
            ))
        }

        Event::Receipt(receipt) => return apply_receipt(receipt, store),

        Event::ContactUpdate(contact) => {
            let id = contact.jid.to_non_ad_string();

            if let Some(lid) = &contact.action.lid_jid
                && contact.jid.is_pn()
            {
                store.link_ids(lid, &id)?;
            }

            if let Some(name) = &contact.action.full_name {
                store.set_full_name(&id, name)?;
            }

            Update::ChatsChanged
        }
        Event::PictureUpdate(change) => {
            let id = store.resolve(&change.jid.to_non_ad_string())?;

            if change.removed {
                forget_avatar(store, &id)?;
            } else {
                store.expire_avatar(&id)?;
            }

            Update::AvatarChanged(id)
        }
        Event::MuteUpdate(mute) => {
            let muted_until = match (mute.action.muted, mute.action.mute_end_timestamp) {
                (Some(true), Some(end)) if end > 0 => end / 1000,
                (Some(true), _) => i64::MAX,
                _ => 0,
            };

            store.set_muted_until(&mute.jid.to_non_ad_string(), muted_until)?;

            return Ok(None);
        }
        Event::MarkChatAsReadUpdate(mark) => {
            let is_read = mark.action.read == Some(true);

            if !is_read {
                return Ok(None);
            }

            store.set_unread(&mark.jid.to_non_ad_string(), 0)?;

            Update::ChatsChanged
        }
        _ => return Ok(None),
    };

    Ok(Some(update))
}

fn apply_receipt(receipt: &Receipt, store: &Store) -> Outcome {
    let chat = receipt.source.chat.to_non_ad_string();

    // read on the phone, so it is read here too
    if receipt.r#type == ReceiptType::ReadSelf {
        store.set_unread(&chat, 0)?;

        return Ok(Some(Update::ChatsChanged));
    }

    // one member reading does not mean the whole group did
    if receipt.source.chat.is_group() {
        return Ok(None);
    }

    let status = match receipt.r#type {
        ReceiptType::Delivered => Status::Delivered,
        ReceiptType::Read | ReceiptType::Played => Status::Read,
        _ => return Ok(None),
    };

    for id in &receipt.message_ids {
        store.raise_status(&chat, id.as_ref(), status)?;
    }

    Ok(Some(Update::ChatsChanged))
}

async fn receive(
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

    let (text, media) = match content::read(&inbound.message) {
        Content::Show { text, media } => (text, media),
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

    let kind = media.as_ref().map_or(Kind::Text, |media| media.kind);
    let message = NewMessage {
        chat: chat.clone(),
        id: inbound.info.id.to_string(),
        sender: sender.clone(),
        from_me,
        text,
        sent_at: inbound.info.timestamp.as_secs(),
        status: Status::Sent,
        media,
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

fn load_group_names(client: Arc<Client>, store: Arc<Store>, mut updates: Sender<Update>) {
    tokio::spawn(async move {
        let account = store.account().await;

        let groups = match client.groups().list_participating().await {
            Ok(groups) => groups,
            Err(error) => {
                log::warn!("failed to load group names: {error}");
                return;
            }
        };

        let Ok(saving) = store.hold_account(account).await else {
            return;
        };

        for group in groups {
            let Some(subject) = group.subject else {
                continue;
            };

            if let Err(error) = store.set_chat_name(&group.id.to_non_ad_string(), &subject) {
                log::error!("failed to save a group name: {error}");
            }
        }

        drop(saving);

        let _ = updates.send(Update::ChatsChanged).await;
    });
}
