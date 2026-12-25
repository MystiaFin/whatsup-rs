use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use iced::futures::SinkExt;
use iced::futures::channel::mpsc::Sender;
use whatsapp_rust::prelude::{Client, Jid};
use whatsapp_rust::{AppStateResyncMode, GroupMetadataResult, WAPatchName};

use super::super::Update;
use crate::store::{RESYNC_CHATS, Store};

// pins and archived chats, then stars and mutes
const CHAT_FACTS: [WAPatchName; 2] = [WAPatchName::RegularLow, WAPatchName::RegularHigh];

// a connection that comes and goes must not ask again each time
static WAS_ASKED: AtomicBool = AtomicBool::new(false);

// earlier versions ignored these. this only reads, the answers arrive as events
pub fn load_missing_chat_facts(client: Arc<Client>, store: Arc<Store>) {
    match store.setting(RESYNC_CHATS) {
        Ok(Some(_)) => {}
        Ok(None) => return,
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

        if let Err(error) = store.remove_setting(RESYNC_CHATS) {
            log::error!("failed to note that pins are loaded: {error}");
        }
    });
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

        drop(saving);

        let _ = updates.send(Update::ChatsChanged).await;

        let group_ids: Vec<Jid> = groups.into_iter().map(|group| group.id).collect();

        load_group_timers(&client, &store, account, &group_ids).await;
    });
}

// the short list above leaves out how long a group keeps its messages
async fn load_group_timers(client: &Client, store: &Store, account: u64, group_ids: &[Jid]) {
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

    for result in results {
        let GroupMetadataResult::Found(group) = result else {
            continue;
        };

        let timer_seconds = group
            .ephemeral
            .and_then(|settings| settings.expiration)
            .unwrap_or(0);

        let saved = store.set_timer(&group.id.to_non_ad_string(), timer_seconds, asked_at);

        if let Err(error) = saved {
            log::error!("failed to save the timer of a group: {error}");
        }
    }
}
