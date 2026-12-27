use std::error::Error;
use std::sync::Arc;

use tokio::sync::Mutex;
use whatsapp_rust::prelude::wa::sync_action_value::favorites_action::Favorite;
use whatsapp_rust::prelude::{Client, Jid, MessageField, wa};
use whatsapp_rust::wacore::appstate::schemas::FAVORITES;
use whatsapp_rust::wacore_binary::JidExt;
use whatsapp_rust::{ClearChatOptions, StarredMessages, SyncActionMessageRange, message_range};

use super::message::Address;
use super::read_marks;
use crate::store::Store;

type Problem = Box<dyn Error + Send + Sync>;

/*
 * everything here happens to a whole chat. whatsapp is asked first, the store only follows
 * once it agreed
 */
pub struct ChatChange {
    pub client: Arc<Client>,
    pub store: Arc<Store>,
    pub chat: String,
}

impl ChatChange {
    // whatsapp can know someone by a private id, the newest message tells by which one
    fn address(&self) -> Result<Jid, Problem> {
        let newest = self.store.newest_known(&self.chat)?;
        let address = newest.map_or_else(|| self.chat.clone(), |target| target.address);

        Ok(address.parse()?)
    }

    // the other devices only touch what was there when it was asked
    fn range(&self) -> Result<Option<SyncActionMessageRange>, Problem> {
        let Some(newest) = self.store.newest_known(&self.chat)? else {
            return Ok(None);
        };

        let address = Address::read(&newest)?;
        let reference = address.reference()?;

        Ok(Some(message_range(
            newest.sent_at,
            None,
            [(reference, newest.sent_at)],
        )))
    }

    pub async fn pin(self, is_pinned: bool) -> Result<(), Problem> {
        let address = self.address()?;
        let actions = self.client.chat_actions();

        let pinned_at = if is_pinned {
            actions.pin_chat(&address).await?;

            chrono::Utc::now().timestamp()
        } else {
            actions.unpin_chat(&address).await?;

            0
        };

        self.store.set_pinned(&self.chat, pinned_at)?;

        Ok(())
    }

    // whatsapp only takes the whole list
    pub async fn set_favorite(self, is_favorite: bool) -> Result<(), Problem> {
        // two changes at once would each forget the other
        static CHANGE: Mutex<()> = Mutex::const_new(());
        let _changing = CHANGE.lock().await;

        if !self.store.knows_favorites()? {
            return Err("your favorites are still loading, try again in a moment".into());
        }

        let address = self.address()?.to_string();
        let ids = self.store.favorites_with(&self.chat, &address, is_favorite)?;
        let favorites = ids.iter().map(|id| {
            let mut favorite = Favorite::default();
            favorite.id = Some(id.clone());

            favorite
        });

        let mut action = wa::sync_action_value::FavoritesAction::default();
        action.favorites = favorites.collect();

        let mut value = wa::SyncActionValue::default();
        value.favorites_action = MessageField::some(action);
        value.timestamp = Some(chrono::Utc::now().timestamp_millis());

        self.client.send_app_state_action(&FAVORITES, &[], &value).await?;
        self.store.set_favorites(&ids)?;

        Ok(())
    }

    pub async fn archive(self, is_archived: bool) -> Result<(), Problem> {
        let address = self.address()?;
        let range = self.range()?;
        let actions = self.client.chat_actions();

        if is_archived {
            actions.archive_chat(&address, range).await?;
            // whatsapp takes the pin away by itself
            self.store.set_pinned(&self.chat, 0)?;
        } else {
            actions.unarchive_chat(&address, range).await?;
        }

        self.store.set_archived(&self.chat, is_archived)?;

        Ok(())
    }

    // unix seconds, 0 for not muted, i64::MAX for ever
    pub async fn mute(self, until: i64) -> Result<(), Problem> {
        let address = self.address()?;
        let actions = self.client.chat_actions();

        match until {
            0 => actions.unmute_chat(&address).await?,
            i64::MAX => actions.mute_chat(&address).await?,
            until => actions.mute_chat_until(&address, until * 1000).await?,
        }

        self.store.set_muted_until(&self.chat, until)?;

        Ok(())
    }

    // seconds, 0 for ever. for messages that are written from now on
    pub async fn set_timer(self, seconds: u32) -> Result<(), Problem> {
        let chat: Jid = self.chat.parse()?;

        if chat.is_group() {
            self.client.groups().set_ephemeral(chat, seconds).await?;
        } else {
            let address = self.address()?;

            self.client
                .set_chat_disappearing_timer(address, seconds)
                .await?;
        }

        let now = chrono::Utc::now().timestamp();
        self.store.set_timer(&self.chat, seconds, now)?;

        Ok(())
    }

    pub async fn mark_read(self) -> Result<(), Problem> {
        let address = self.address()?;
        let range = self.range()?;

        read_marks::mark_read(self.client.clone(), self.store.clone(), self.chat).await;
        self.client
            .chat_actions()
            .mark_chat_as_read(&address, true, range)
            .await?;

        Ok(())
    }

    pub async fn mark_unread(self) -> Result<(), Problem> {
        let address = self.address()?;
        let range = self.range()?;

        self.client
            .chat_actions()
            .mark_chat_as_read(&address, false, range)
            .await?;
        self.store.set_marked_unread(&self.chat, true)?;

        Ok(())
    }

    pub async fn clear(self) -> Result<(), Problem> {
        let address = self.address()?;
        let range = self.range()?;
        let until = self.store.newest_at(&self.chat)?;
        let options = ClearChatOptions::default().with_starred_messages(StarredMessages::Keep);

        self.client
            .chat_actions()
            .clear_chat_with_options(&address, options, range)
            .await?;
        self.store.clear_chat(&self.chat, until, false)?;

        Ok(())
    }

    pub async fn delete(self) -> Result<(), Problem> {
        let address = self.address()?;
        let range = self.range()?;
        let until = self.store.newest_at(&self.chat)?;

        self.client
            .chat_actions()
            .delete_chat(&address, true, range)
            .await?;
        self.store.delete_chat(&self.chat, until)?;

        Ok(())
    }

    pub async fn leave_group(self) -> Result<(), Problem> {
        let group: Jid = self.chat.parse()?;

        self.client.groups().leave(group).await?;
        self.store.set_left(&self.chat, true)?;

        Ok(())
    }
}
