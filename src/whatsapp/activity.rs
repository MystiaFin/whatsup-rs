use std::time::Duration;

use whatsapp_rust::prelude::{Client, Jid};
use whatsapp_rust::types::events::{ChatPresenceUpdate, PresenceUpdate};
use whatsapp_rust::types::presence::{ChatActivity, PresenceStatus};

use super::Update;
use super::people::read_id;
use crate::store::Store;

const LIMIT: Duration = Duration::from_secs(5);

// what someone does in a chat right now
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    Typing,
    Recording,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    Online,
    LastSeen(i64),
}

#[derive(Debug, Clone)]
pub struct ActivityChange {
    pub chat: String,
    pub person: String,
    pub name: String,
    // none when it is over
    pub activity: Option<Activity>,
}

pub fn read_activity(
    update: &ChatPresenceUpdate,
    store: &Store,
) -> rusqlite::Result<Option<Update>> {
    // written on the phone
    if update.source.is_from_me {
        return Ok(None);
    }

    let person = store.resolve(&update.source.sender.to_non_ad_string())?;
    let activity = match update.state {
        ChatActivity::Typing => Some(Activity::Typing),
        ChatActivity::RecordingAudio => Some(Activity::Recording),
        _ => None,
    };

    Ok(Some(Update::Activity(ActivityChange {
        chat: store.resolve(&update.source.chat.to_non_ad_string())?,
        name: store.display_name(&person)?,
        person,
        activity,
    })))
}

pub fn read_presence(update: &PresenceUpdate, store: &Store) -> rusqlite::Result<Option<Update>> {
    let person = store.resolve(&update.from.to_non_ad_string())?;
    let last_seen = update.last_seen.map(|time| time.as_secs());

    let presence = match update.status {
        PresenceStatus::Available => Some(Presence::Online),
        _ => last_seen.map(Presence::LastSeen),
    };

    Ok(Some(Update::Presence(person, presence)))
}

pub async fn tell_activity(client: &Client, chat: &str, activity: Option<Activity>) {
    let state = match activity {
        Some(Activity::Typing) => ChatActivity::Typing,
        Some(Activity::Recording) => ChatActivity::RecordingAudio,
        None => ChatActivity::Idle,
    };

    within_limit(chat, async |chat| {
        client.chatstate().send(&chat, state).await.map_err(|error| error.to_string())
    })
    .await;
}

// whatsapp tells about someone only as long as i ask for it
pub async fn watch_person(client: &Client, person: &str, is_watched: bool) {
    within_limit(person, async |person| {
        let answer = if is_watched {
            client.presence().subscribe(person).await
        } else {
            client.presence().unsubscribe(&person).await
        };

        answer.map_err(|error| error.to_string())
    })
    .await;
}

// nothing here is worth more than a line in the log
async fn within_limit(id: &str, work: impl AsyncFnOnce(Jid) -> Result<(), String>) {
    let Ok(id) = read_id(id) else {
        return;
    };

    match tokio::time::timeout(LIMIT, work(id)).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => log::info!("failed to tell or ask what someone does: {error}"),
        Err(_) => log::info!("telling or asking what someone does took too long"),
    }
}
