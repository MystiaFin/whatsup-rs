use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use iced::futures::SinkExt;
use iced::futures::channel::mpsc::Sender;
use whatsapp_rust::prelude::{Client, Jid};
use whatsapp_rust::{AppStateResyncMode, GroupMetadata, GroupMetadataResult, WAPatchName};

use super::super::Update;
use super::super::group::save_members;
use super::super::timer::read_group_timer;
use crate::store::{RESYNC_CHATS, Store};

// pins and archived chats, then stars and mutes
const CHAT_FACTS: [WAPatchName; 2] = [WAPatchName::RegularLow, WAPatchName::RegularHigh];

// a connection that comes and goes must not ask again each time
static WAS_ASKED: AtomicBool = AtomicBool::new(false);

// earlier versions ignored these, and a phone without favorites never says so by itself.
// this only reads, the answers arrive as events
pub fn load_missing_chat_facts(client: Arc<Client>, store: Arc<Store>) {
    match is_complete(&store) {
        Ok(false) => {}
        Ok(true) => return,
        Err(error) => {
            log::error!("failed to read what is missing: {error}");
            return;
        }
    }

    // only a flag, nothing else is read after it
    if WAS_ASKED.swap(true, Ordering::Relaxed) {
        return;
    }

    tokio::spawn(async move {
        let account = store.account().await;
        let resync = client.resync_app_state(CHAT_FACTS, AppStateResyncMode::Snapshot);

        match resync.await {
            Ok(report) if report.all_synced() => {}
            Ok(_) => {
                log::warn!("failed to load all pins and archived chats");
                return;
            }
            Err(error) => {
                log::warn!("failed to load pins and archived chats: {error}");
                return;
            }
        }

        let Ok(_saving) = store.hold_account(account).await else {
            return;
        };

        let noted = store.remove_setting(RESYNC_CHATS).and_then(|()| store.note_favorites_known());

        if let Err(error) = noted {
            log::error!("failed to note that pins are loaded: {error}");
        }
    });
}

fn is_complete(store: &Store) -> rusqlite::Result<bool> {
    Ok(store.setting(RESYNC_CHATS)?.is_none() && store.knows_favorites()?)
}

pub fn load_groups(client: Arc<Client>, store: Arc<Store>, mut updates: Sender<Update>) {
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

        for group in &groups {
            let Some(subject) = &group.subject else {
                continue;
            };

            if let Err(error) = store.set_chat_name(&group.id.to_non_ad_string(), subject) {
                log::error!("failed to save a group name: {error}");
            }
        }

        let current_ids: Vec<String> = groups
            .iter()
            .map(|group| group.id.to_non_ad_string())
            .collect();

        if let Err(error) = store.set_current_groups(&current_ids) {
            log::error!("failed to save which groups i am in: {error}");
        }

        drop(saving);

        let _ = updates.send(Update::ChatsChanged).await;

        let group_ids: Vec<Jid> = groups.into_iter().map(|group| group.id).collect();

        load_group_facts(&client, &store, account, &group_ids).await;
    });
}

// the short list above leaves out the members and how long a group keeps its messages
async fn load_group_facts(client: &Client, store: &Store, account: u64, group_ids: &[Jid]) {
    let asked_at = chrono::Utc::now().timestamp();

    let results = match client.groups().fetch_metadata_batch(group_ids).await {
        Ok(results) => results,
        Err(error) => {
            log::warn!("failed to load the timers of groups: {error}");
            return;
        }
    };

    let Ok(_saving) = store.hold_account(account).await else {
        return;
    };

    let own_ids = [client.pn(), client.lid()];

    for result in results {
        let GroupMetadataResult::Found(group) = result else {
            continue;
        };

        let saved = save_group_facts(store, &group, asked_at)
            .and_then(|()| save_members(&group, &own_ids, store));

        if let Err(error) = saved {
            log::error!("failed to save what is known about a group: {error}");
        }
    }
}

fn save_group_facts(store: &Store, group: &GroupMetadata, asked_at: i64) -> rusqlite::Result<()> {
    let id = group.id.to_non_ad_string();
    let other_members = group.participants.len().saturating_sub(1);

    store.set_timer(&id, read_group_timer(group), asked_at)?;
    store.set_other_members(&id, other_members)
}
