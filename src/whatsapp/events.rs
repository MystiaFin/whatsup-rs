mod connected;
mod receive;

use std::error::Error;
use std::sync::Arc;

use iced::futures::SinkExt;
use iced::futures::channel::mpsc::Sender;
use whatsapp_rust::prelude::{Client, Event};
use whatsapp_rust::types::events::Receipt;
use whatsapp_rust::types::presence::ReceiptType;
use whatsapp_rust::wacore_binary::JidExt;

use super::avatar::forget_avatar;
use super::{Update, history};
use crate::store::{Status, Store};

use self::connected::load_group_names;
use self::receive::receive;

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
