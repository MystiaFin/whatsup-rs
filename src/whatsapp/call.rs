use std::sync::Arc;

use whatsapp_rust::types::call::{CallAction, IncomingCall};
use whatsapp_rust::voip::{CallEvent, CallHandle};
use whatsapp_rust::wacore::voip_control::CallPhase;
use whatsapp_rust::{Client, Jid};

use super::Update;
use crate::media::call_sound::{CallSound, Held};
use crate::store::Store;

// someone calls, it can be answered as long as it rings
#[derive(Debug, Clone)]
pub struct CallOffer {
    pub id: String,
    // the chat with whoever calls
    pub chat: String,
    offer: Arc<IncomingCall>,
}

// a call i started or answered. dropping it lets go of the microphone, but does not hang up
#[derive(Clone)]
pub struct LiveCall {
    handle: CallHandle,
    _devices: Arc<Held>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CallProgress {
    Calling,
    Ringing,
    Connecting,
    Talking,
    Over,
}

impl std::fmt::Debug for LiveCall {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("LiveCall")
    }
}

impl LiveCall {
    pub fn progress(&self) -> CallProgress {
        if self.handle.media_connected() {
            return CallProgress::Talking;
        }

        match self.handle.phase() {
            None | Some(CallPhase::Ended) => CallProgress::Over,
            Some(CallPhase::Idle | CallPhase::Calling) => CallProgress::Calling,
            Some(CallPhase::Ringing) => CallProgress::Ringing,
            Some(_) => CallProgress::Connecting,
        }
    }

    pub fn id(&self) -> String {
        String::from(self.handle.call_id())
    }

    pub async fn hang_up(self) {
        self.handle.terminate().await;
    }

    pub async fn set_muted(self, is_muted: bool) -> Result<(), String> {
        self.handle
            .set_muted(is_muted)
            .await
            .map_err(|error| error.to_string())
    }
}

pub async fn start_call(client: Arc<Client>, chat: String) -> Result<LiveCall, String> {
    let person: Jid = chat.parse().map_err(|_| format!("{chat} is not an address"))?;
    let CallSound { spoken, heard, devices } = open_sound().await?;

    let started = client.voip().call(&person).audio(spoken, heard).start().await;

    begin(started, devices)
}

pub async fn answer_call(client: Arc<Client>, offer: CallOffer) -> Result<LiveCall, String> {
    let CallSound { spoken, heard, devices } = open_sound().await?;

    let answered = client
        .voip()
        .accept(&offer.offer)
        .audio(spoken, heard)
        .start()
        .await;

    begin(answered, devices)
}

pub async fn decline_call(client: Arc<Client>, offer: CallOffer) {
    if let Err(error) = client.voip().reject(&offer.offer).await {
        log::warn!("failed to decline a call: {error}");
    }
}

async fn open_sound() -> Result<CallSound, String> {
    tokio::task::spawn_blocking(CallSound::open)
        .await
        .map_err(|error| error.to_string())?
}

fn begin<Error: std::fmt::Display>(
    call: Result<CallHandle, Error>,
    devices: Held,
) -> Result<LiveCall, String> {
    let handle = call.map_err(|error| error.to_string())?;

    log_problems(&handle);

    Ok(LiveCall {
        handle,
        _devices: Arc::new(devices),
    })
}

// the only place that tells why a call has no sound
fn log_problems(handle: &CallHandle) {
    let Some(mut events) = handle.take_events() else {
        return;
    };

    tokio::spawn(async move {
        while let Ok(event) = events.recv().await {
            match event {
                CallEvent::RelayAllocateFailed(code) => log::warn!("the relay refused: {code}"),
                CallEvent::RelayAllocateTimedOut => log::warn!("the relay did not answer"),
                CallEvent::RelayReconnectTimedOut => log::warn!("the relay was lost"),
                CallEvent::MediaSetupFailed(reason) => log::warn!("a call has no sound: {reason}"),
                CallEvent::ForeignAudio(_) => log::debug!("sound in a codec that is not played"),
                CallEvent::AudioFormatMismatch { .. } => log::warn!("a call has no shared format"),
                _ => {}
            }
        }
    });
}

// none for what does not matter here. groups only ring on the phone
pub fn read_call(call: &IncomingCall, store: &Store) -> Option<Update> {
    let id = String::from(call.action.call_id());

    match &call.action {
        CallAction::Offer { group_jid, caller_pn, .. } => {
            if group_jid.is_some() || call.group.is_some() || call.call_ended {
                return None;
            }

            let caller = caller_pn.as_ref().unwrap_or(&call.from).to_non_ad_string();
            let chat = store.resolve(&caller).unwrap_or(caller);

            Some(Update::CallOffered(CallOffer {
                id,
                chat,
                offer: Arc::new(call.clone()),
            }))
        }
        CallAction::Terminate { .. } => Some(Update::CallWithdrawn(id)),
        _ => None,
    }
}
