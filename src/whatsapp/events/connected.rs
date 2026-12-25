use std::sync::Arc;

use iced::futures::SinkExt;
use iced::futures::channel::mpsc::Sender;
use whatsapp_rust::prelude::Client;

use super::super::Update;
use crate::store::Store;

pub fn load_group_names(client: Arc<Client>, store: Arc<Store>, mut updates: Sender<Update>) {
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
