use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use iced::futures::SinkExt;
use iced::futures::channel::mpsc::Sender;
use tokio::sync::mpsc;
use whatsapp_rust::PresencePolicy;
use whatsapp_rust::prelude::{Bot, BotHandle, Client, EventDelivery, SqliteStore};
use whatsapp_rust::wacore::store::DevicePropsOverride;

use super::{Command, StopReason, Update, events, history, tell_activity, watch_person};
use super::history::PartKeeper;
use crate::paths;
use crate::store::Store;

const WAITING_EVENTS: usize = 4096;
const WAITING_COMMANDS: usize = 32;
const SHUTDOWN_LIMIT: Duration = Duration::from_secs(5);
const LOGOUT_LIMIT: Duration = Duration::from_secs(5);
const ANNOUNCE_LIMIT: Duration = Duration::from_secs(5);

struct Session {
    handle: BotHandle,
    // from then on the user need not hear about it
    is_leaving: Arc<AtomicBool>,
}

/// Keeps one linked device running until the UI asks to quit.
pub async fn run(store: Arc<Store>, mut updates: Sender<Update>) {
    let (commands, mut inbox) = mpsc::channel(WAITING_COMMANDS);

    let _ = updates.send(Update::Ready(commands)).await;

    // read before the connection brings new ones
    match store.unfinished_history_parts() {
        Ok(ids) => {
            tokio::spawn(history::import_kept_parts(ids, store.clone(), updates.clone()));
        }
        Err(error) => log::error!("failed to look for unfinished history: {error}"),
    }

    loop {
        let command = match start(&store, &updates).await {
            Ok(session) => wait_for_command(session, &mut inbox).await,
            Err(error) => {
                log::error!("failed to start the session: {error}");
                let _ = updates.send(Update::Stopped(StopReason::CouldNotStart)).await;

                wait_for_end(&mut inbox).await
            }
        };

        match command {
            Some(Command::LinkAgain) => {
                if let Err(error) = paths::remove_session() {
                    log::error!("failed to remove the old session: {error}");
                }
            }
            Some(Command::Restart) => {}
            _ => {
                let _ = updates.send(Update::Closed).await;
                return;
            }
        }
    }
}

async fn start(store: &Arc<Store>, updates: &Sender<Update>) -> Result<Session, String> {
    let session_file = paths::session_file();
    let session = SqliteStore::open(&session_file.to_string_lossy())
        .await
        .map_err(|error| error.to_string())?;

    let event_store = store.clone();
    let event_updates = updates.clone();
    let is_leaving = Arc::new(AtomicBool::new(false));
    let is_over = is_leaving.clone();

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
        .with_event_handler(PartKeeper(store.clone()))
        .on_event(move |event, client| {
            let store = event_store.clone();
            let updates = event_updates.clone();
            let is_over = is_over.clone();

            async move {
                // only a flag, nothing else is read after it
                if !is_over.load(Ordering::Relaxed) {
                    events::handle(event, client, store, updates).await;
                }
            }
        })
        .build()
        .await
        .map_err(|error| error.to_string())?;

    let _ = updates.clone().send(Update::Client(bot.client())).await;

    Ok(Session {
        handle: bot.spawn(),
        is_leaving,
    })
}

async fn wait_for_command(
    session: Session,
    inbox: &mut mpsc::Receiver<Command>,
) -> Option<Command> {
    let Session {
        mut handle,
        is_leaving,
    } = session;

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
            Some(Command::TellActivity(chat, activity)) => {
                tell_activity(&handle.client(), &chat, activity).await;
            }
            Some(Command::WatchPerson(person, is_watched)) => {
                watch_person(&handle.client(), &person, is_watched).await;
            }
            command => break command,
        }
    };

    if let Some(Command::LinkAgain) = command {
        is_leaving.store(true, Ordering::Relaxed);
        log_out(&handle.client()).await;
    }

    // a clean stop writes the encryption state to disk
    if tokio::time::timeout(SHUTDOWN_LIMIT, handle.shutdown()).await.is_err() {
        log::warn!("whatsapp took too long to shut down");
    }

    command
}

// otherwise the phone would list this device twice
async fn log_out(client: &Arc<Client>) {
    match tokio::time::timeout(LOGOUT_LIMIT, client.logout()).await {
        Ok(report) => log::info!("logged out: {:?}", report.deregistration),
        Err(_) => log::warn!("logging out took too long"),
    }
}

// without a session there is nobody to tell that i am here
async fn wait_for_end(inbox: &mut mpsc::Receiver<Command>) -> Option<Command> {
    loop {
        match inbox.recv().await {
            Some(
                Command::SetAvailable(_)
                | Command::TellActivity(..)
                | Command::WatchPerson(..),
            ) => {}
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
