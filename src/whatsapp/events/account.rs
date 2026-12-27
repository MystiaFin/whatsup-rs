use whatsapp_rust::prelude::{Event, MessageField, wa};

use super::super::Update;
use super::super::avatar::forget_avatar;
use super::super::content::to_seconds;
use super::Outcome;
use crate::store::Store;

type MessageRange = MessageField<wa::sync_action_value::SyncActionMessageRange>;

// what was changed on the phone or another device
pub fn apply_account_change(event: &Event, store: &Store) -> Outcome {
    match event {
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
        }
        Event::PictureUpdate(change) => {
            let id = store.resolve(&change.jid.to_non_ad_string())?;

            if change.removed {
                forget_avatar(store, &id)?;
            } else {
                store.expire_avatar(&id)?;
            }

            return Ok(Some(Update::AvatarChanged(id)));
        }

        Event::MuteUpdate(mute) => {
            let muted_until = match (mute.action.muted, mute.action.mute_end_timestamp) {
                (Some(true), Some(end)) if end > 0 => end / 1000,
                (Some(true), _) => i64::MAX,
                _ => 0,
            };

            store.set_muted_until(&mute.jid.to_non_ad_string(), muted_until)?;
        }
        Event::PinUpdate(pin) => {
            let is_pinned = pin.action.pinned == Some(true);
            let pinned_at = if is_pinned { pin.timestamp.as_secs().max(1) } else { 0 };

            store.set_pinned(&pin.jid.to_non_ad_string(), pinned_at)?;
        }
        Event::ArchiveUpdate(archive) => {
            let is_archived = archive.action.archived == Some(true);

            store.set_archived(&archive.jid.to_non_ad_string(), is_archived)?;
        }
        Event::FavoritesUpdate(favorites) => {
            let ids = favorites.action.favorites.iter().filter_map(|favorite| favorite.id.clone());

            store.set_favorites(&ids.collect::<Vec<_>>())?;
        }
        Event::StarUpdate(star) => {
            let is_starred = star.action.starred == Some(true);
            let chat = star.chat_jid.to_non_ad_string();

            store.set_starred(&chat, &star.message_id, is_starred)?;
        }

        _ => return apply_new_change(event, store),
    }

    Ok(Some(Update::ChatsChanged))
}

// the first sync repeats old actions, what is stored here can be newer than those
fn apply_new_change(event: &Event, store: &Store) -> Outcome {
    match event {
        Event::MarkChatAsReadUpdate(mark) if !mark.from_full_sync => {
            let chat = mark.jid.to_non_ad_string();
            let is_read = mark.action.read == Some(true);

            if is_read {
                store.set_unread(&chat, 0)?;
            } else {
                store.set_marked_unread(&chat, true)?;
            }
        }
        Event::DeleteChatUpdate(deletion) if !deletion.from_full_sync => {
            let last_deleted_at = read_end(&deletion.action.message_range)
                .unwrap_or(deletion.timestamp.as_secs());

            store.delete_chat(&deletion.jid.to_non_ad_string(), last_deleted_at)?;
        }
        Event::ClearChatUpdate(clearing) if !clearing.from_full_sync => {
            let last_cleared_at = read_end(&clearing.action.message_range)
                .unwrap_or(clearing.timestamp.as_secs());

            store.clear_chat(
                &clearing.jid.to_non_ad_string(),
                last_cleared_at,
                clearing.delete_starred,
            )?;
        }
        Event::DeleteMessageForMeUpdate(deletion) if !deletion.from_full_sync => {
            store.remove_message(&deletion.chat_jid.to_non_ad_string(), &deletion.message_id)?;
        }

        _ => return Ok(None),
    }

    Ok(Some(Update::ChatsChanged))
}

// the last second an action covers, none when it does not say
fn read_end(range: &MessageRange) -> Option<i64> {
    let last_message_at = range.as_option()?.last_message_timestamp?;

    (last_message_at > 0).then(|| to_seconds(last_message_at))
}
