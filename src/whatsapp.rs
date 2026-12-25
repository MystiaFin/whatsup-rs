mod avatar;
mod content;
mod events;
mod history;
mod media;
mod send;
mod session;
mod timer;

pub use avatar::{CachedAvatar, FetchedAvatar, fetch_avatar, load_avatar};
pub use content::{notice, preview};
pub use history::request_history;
pub use media::download_media;
pub use send::{mark_read, send_image, send_text};
pub use session::run;

use std::sync::Arc;

use whatsapp_rust::Client;

/// What the connection tells the UI.
#[derive(Clone)]
pub enum Update {
    /// first thing sent, lets the ui talk back
    Ready(tokio::sync::mpsc::Sender<Command>),
    Client(Arc<Client>),
    QrCode(String),
    Paired,
    Connected,
    Disconnected,
    /// something in the store is different now
    ChatsChanged,
    /// the phone sent older messages for the request with this id
    HistoryAnswered(String),
    /// the profile picture of this id is new or gone
    AvatarChanged(String),
    NewMessage(Incoming),
    /// the session is over, only linking again brings it back
    Stopped(String),
    Closed,
}

// the client has no Debug, iced asks for one on messages
impl std::fmt::Debug for Update {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Update")
    }
}

/// A message that just arrived live, as opposed to history.
#[derive(Debug, Clone)]
pub struct Incoming {
    pub chat: String,
    pub title: String,
    pub body: String,
    pub muted: bool,
}

#[derive(Debug, Clone, Copy)]
pub enum Command {
    LinkAgain,
    Quit,
}
