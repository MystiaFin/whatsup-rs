mod account;
mod connected;
mod receive;

use std::error::Error;
use std::sync::Arc;

use iced::futures::SinkExt;
use iced::futures::channel::mpsc::Sender;
use whatsapp_rust::prelude::{Client, Event, ProtoMessage};
use whatsapp_rust::types::events::{GroupUpdate, Receipt};
use whatsapp_rust::types::presence::ReceiptType;
use whatsapp_rust::wacore::stanza::groups::GroupNotificationAction;
use whatsapp_rust::wacore_binary::JidExt;

use super::account::link_number;
use super::activity::{read_activity, read_presence};
use super::call::read_call;
use super::call_log::{read_ended_elsewhere, read_missed, read_record, read_sync};
use super::{StopReason, Update, history};
use crate::paths;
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
                let outcome = receive(message, &client, &store).await;
                report(outcome, &mut updates).await;
            }

            return;
        }
        Event::UndecryptableMessage(undecryptable) => {
            receive_undecryptable(undecryptable, &client, &store).await
        }
        Event::HistorySync(sync) => history::import(sync, store, &mut updates).await,
        Event::PairSuccess(pairing) => {
            use_number(&pairing.id.user, &store, &mut updates).await;

            Ok(Some(Update::Paired))
        }
        Event::Connected(_) => {
            // also here, because earlier versions did not write it down
            if let Some(phone) = client.pn() {
                use_number(&phone.user, &store, &mut updates).await;
            }

            load_missing_chat_facts(client.clone(), store.clone());
            load_groups(client, store, updates.clone());

            Ok(Some(Update::Connected))
        }
        other => apply(other, &store),
    };

    report(outcome, &mut updates).await;
}

// the chats of another account go before its own arrive
async fn use_number(number: &str, store: &Store, updates: &mut Sender<Update>) {
    match link_number(store, number, &paths::media_dir()).await {
        Ok(false) => {}
        Ok(true) => {
            let _ = updates.send(Update::AccountChanged).await;
        }
        Err(error) => log::error!("failed to look whose chats are stored: {error}"),
    }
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

// Events that need no network and no waiting.
fn apply(event: &Event, store: &Store) -> Outcome {
    let update = match event {
        Event::PairingQrCode(qr) => Update::QrCode(qr.code.clone()),
        Event::Disconnected(_) => Update::Disconnected,
        Event::SelfPushNameUpdated(_) => Update::OwnNameKnown,

        Event::PairError(_) => Update::Stopped(StopReason::LinkingFailed),
        Event::PairingQrCodesExhausted(_) => Update::Stopped(StopReason::CodeExpired),
        Event::LoggedOut(_) => Update::Stopped(StopReason::LoggedOut),
        Event::StreamReplaced(_) => Update::Stopped(StopReason::OpenedElsewhere),
        Event::ClientOutdated(_) => Update::Stopped(StopReason::Outdated),
        Event::TemporaryBan(ban) => {
            let hours = ban.expire.as_secs().div_ceil(3600);

            Update::Stopped(StopReason::Banned { hours })
        }

        Event::ChatPresence(update) => return Ok(read_activity(update, store)?),
        Event::Presence(update) => return Ok(read_presence(update, store)?),

        Event::IncomingCall(call) => return Ok(read_call(call, store)),
        Event::MissedCall(call) => {
            store.add_missed_call(&read_missed(call))?;

            Update::CallWithdrawn(call.call_id.clone())
        }
        Event::CallEndedElsewhere(call) => {
            store.add_live_call(&read_ended_elsewhere(call))?;

            Update::CallWithdrawn(call.call_id.clone())
        }
        Event::CallLogSync(sync) => {
            let Some(call) = read_sync(sync, store) else {
                return Ok(None);
            };

            // the first sync repeats all of them
            if sync.from_full_sync {
                store.add_old_call(&call, &sync.record.encode_to_vec())?;

                return Ok(None);
            }

            store.add_live_call(&call)?;

            Update::ChatsChanged
        }
        // the same records as in the history, but these know who began
        Event::CallLogHistory(old) => {
            if let Some(call) = read_record(&old.record, old.from_me, store) {
                store.add_old_call(&call, &old.record.encode_to_vec())?;
            }

            return Ok(None);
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

// how far the message came, and when. none for what is not shown
fn read_receipt(receipt: &Receipt) -> Option<(Status, Seen)> {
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
        _ => return None,
    };

    Some((status, seen))
}

fn apply_receipt(receipt: &Receipt, store: &Store) -> Outcome {
    let chat = receipt.source.chat.to_non_ad_string();

    // read on the phone, so it is read here too
    if receipt.r#type == ReceiptType::ReadSelf {
        store.set_unread(&chat, 0)?;

        return Ok(Some(Update::ChatsChanged));
    }

    // heard on the phone
    if receipt.r#type == ReceiptType::PlayedSelf {
        for id in &receipt.message_ids {
            store.set_played(&chat, id.as_ref(), false)?;
        }

        return Ok(Some(Update::ChatsChanged));
    }

    let Some((status, seen)) = read_receipt(receipt) else {
        return Ok(None);
    };

    let reader = receipt.source.sender.to_non_ad_string();

    // one member reading does not mean the whole group did
    let is_group = receipt.source.chat.is_group();

    let mut has_changed = !is_group;

    for id in &receipt.message_ids {
        store.add_receipt(&chat, id.as_ref(), &reader, seen)?;

        if seen.played_at.is_some() {
            store.set_played(&chat, id.as_ref(), true)?;
            has_changed = true;
        }

        if is_group {
            has_changed |= store.raise_group_status(&chat, id.as_ref())?;
        } else {
            store.raise_status(&chat, id.as_ref(), status)?;
        }
    }

    Ok(has_changed.then_some(Update::ChatsChanged))
}
