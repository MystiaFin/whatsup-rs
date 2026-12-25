use std::sync::Arc;
use std::time::Duration;

use iced::futures::SinkExt;
use iced::futures::channel::mpsc::Sender;
use tokio::sync::mpsc;
use whatsapp_rust::PresencePolicy;
use whatsapp_rust::prelude::{Bot, BotHandle, Client, EventDelivery, SqliteStore};
use whatsapp_rust::wacore::store::DevicePropsOverride;

use super::{Command, Update, events};
use crate::paths;
use crate::store::Store;

const WAITING_EVENTS: usize = 4096;
const WAITING_COMMANDS: usize = 32;
const SHUTDOWN_LIMIT: Duration = Duration::from_secs(5);
const ANNOUNCE_LIMIT: Duration = Duration::from_secs(5);

/// Keeps one linked device running until the UI asks to quit.
pub async fn run(store: Arc<Store>, mut updates: Sender<Update>) {
    let (commands, mut inbox) = mpsc::channel(WAITING_COMMANDS);

    let _ = updates.send(Update::Ready(commands)).await;

    loop {
        let command = match start(&store, &updates).await {
            Ok(handle) => wait_for_command(handle, &mut inbox).await,
            Err(error) => {
                let reason = format!("Could not start: {error}");
                let _ = updates.send(Update::Stopped(reason)).await;

                wait_for_end(&mut inbox).await
            }
        };

        if let Some(Command::LinkAgain) = command {
            forget_account(&store).await;
            let _ = updates.send(Update::ChatsChanged).await;

            continue;
        }

        let _ = updates.send(Update::Closed).await;
        return;
    }
}

async fn start(store: &Arc<Store>, updates: &Sender<Update>) -> Result<BotHandle, String> {
    let session_file = paths::session_file();
    let session = SqliteStore::open(&session_file.to_string_lossy())
        .await
        .map_err(|error| error.to_string())?;

    let event_store = store.clone();
    let event_updates = updates.clone();

    let bot = Bot::builder()
        .with_backend(session)
        // the name shown on the phone under linked devices
        .with_device_props(DevicePropsOverride::new().with_os("wa-iced-client"))
        // while this device counts as available, the phone does not ring
        .with_presence_policy(PresencePolicy::Manual)
        // an edit must not overtake the message it edits
        .with_event_delivery(EventDelivery::Ordered {
            capacity: WAITING_EVENTS,
        })
        .on_event(move |event, client| {
            events::handle(event, client, event_store.clone(), event_updates.clone())
        })
        .build()
        .await
        .map_err(|error| error.to_string())?;

    let _ = updates.clone().send(Update::Client(bot.client())).await;

    Ok(bot.spawn())
}

async fn wait_for_command(
    mut handle: BotHandle,
    inbox: &mut mpsc::Receiver<Command>,
) -> Option<Command> {
    let command = loop {
        let command = tokio::select! {
            // events.rs already told the ui why the session ended
            _ = &mut handle => return wait_for_end(inbox).await,
            command = inbox.recv() => command,
        };

        match command {
            Some(Command::SetAvailable(is_available)) => {
                set_available(&handle.client(), is_available).await;
            }
            command => break command,
        }
    };

    // a clean stop writes the encryption state to disk
    if tokio::time::timeout(SHUTDOWN_LIMIT, handle.shutdown()).await.is_err() {
        log::warn!("whatsapp took too long to shut down");
    }

    command
}

// without a session there is nobody to tell that i am here
async fn wait_for_end(inbox: &mut mpsc::Receiver<Command>) -> Option<Command> {
    loop {
        match inbox.recv().await {
            Some(Command::SetAvailable(_)) => {}
            command => return command,
        }
    }
}

// one after the other, so the last one counts
async fn set_available(client: &Client, is_available: bool) {
    let presence = client.presence();

    let announce = async {
        if is_available {
            presence.set_available().await
        } else {
            presence.set_unavailable().await
        }
    };

    match tokio::time::timeout(ANNOUNCE_LIMIT, announce).await {
        Ok(Ok(())) => {}
        // it follows with the next connection, or once the name is known
        Ok(Err(error)) => log::info!("failed to announce the presence: {error}"),
        Err(_) => log::info!("announcing the presence took too long"),
    }
}

async fn forget_account(store: &Store) {
    let _account = store.change_account().await;

    if let Err(error) = paths::remove_session() {
        log::error!("failed to remove the old session: {error}");
    }

    if let Err(error) = store.clear() {
        log::error!("failed to clear the old chats: {error}");
    }
}
