mod account;
mod connected;
mod receive;

use std::error::Error;
use std::sync::Arc;

use iced::futures::SinkExt;
use iced::futures::channel::mpsc::Sender;
use whatsapp_rust::prelude::{Client, Event};
use whatsapp_rust::types::events::{GroupUpdate, Receipt};
use whatsapp_rust::types::presence::ReceiptType;
use whatsapp_rust::wacore::stanza::groups::GroupNotificationAction;
use whatsapp_rust::wacore_binary::JidExt;

use super::{Update, history};
use crate::store::{Seen, Status, Store};

use self::account::apply_account_change;
use self::connected::{load_groups, load_missing_chat_facts};
use self::receive::{receive, receive_undecryptable};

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
        Event::UndecryptableMessage(undecryptable) => {
            receive_undecryptable(undecryptable, &client, &store).await
        }
        Event::HistorySync(sync) => history::import(sync, store).await,
        Event::Connected(_) => {
            load_missing_chat_facts(client.clone(), store.clone());
            load_groups(client, store, updates.clone());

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
        Event::SelfPushNameUpdated(_) => Update::OwnNameKnown,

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

        Event::GroupUpdate(change) => return apply_group_change(change, store),

        other => return apply_account_change(other, store),
    };

    Ok(Some(update))
}

fn apply_group_change(change: &GroupUpdate, store: &Store) -> Outcome {
    if let GroupNotificationAction::Ephemeral { expiration, .. } = &*change.action {
        let group = change.group_jid.to_non_ad_string();

        store.set_timer(&group, *expiration, change.timestamp.as_secs())?;
    }

    Ok(None)
}

fn apply_receipt(receipt: &Receipt, store: &Store) -> Outcome {
    let chat = receipt.source.chat.to_non_ad_string();

    // read on the phone, so it is read here too
    if receipt.r#type == ReceiptType::ReadSelf {
        store.set_unread(&chat, 0)?;

        return Ok(Some(Update::ChatsChanged));
    }

    let received_at = Some(receipt.timestamp.as_secs());
    let mut seen = Seen::default();

    let status = match receipt.r#type {
        ReceiptType::Delivered => {
            seen.delivered_at = received_at;

            Status::Delivered
        }
        ReceiptType::Read => {
            seen.read_at = received_at;

            Status::Read
        }
        ReceiptType::Played => {
            seen.played_at = received_at;

            Status::Read
        }
        _ => return Ok(None),
    };

    let reader = receipt.source.sender.to_non_ad_string();

    // one member reading does not mean the whole group did
    let is_group = receipt.source.chat.is_group();

    let mut has_changed = !is_group;

    for id in &receipt.message_ids {
        store.add_receipt(&chat, id.as_ref(), &reader, seen)?;

        if is_group {
            has_changed |= store.raise_group_status(&chat, id.as_ref())?;
        } else {
            store.raise_status(&chat, id.as_ref(), status)?;
        }
    }

    Ok(has_changed.then_some(Update::ChatsChanged))
}
