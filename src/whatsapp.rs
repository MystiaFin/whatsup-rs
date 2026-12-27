mod account;
mod activity;
mod avatar;
mod business;
mod call;
mod call_log;
mod chat_change;
mod contacts;
mod content;
mod download;
mod events;
mod forward;
mod group;
mod history;
mod media;
mod new_file;
mod message;
mod outbox;
mod people;
mod profile;
mod read_marks;
mod session;
mod timer;
mod write;

pub use activity::{Activity, ActivityChange, Presence, tell_activity, watch_person};
pub use avatar::{CachedAvatar, FetchedAvatar, fetch_avatar, load_avatar, load_large_avatar, load_whole_avatar};
pub use call::{CallOffer, CallProgress, LiveCall, answer_call, decline_call, start_call};
pub use chat_change::ChatChange;
pub use contacts::{
    ContactToSave, GroupToCreate, create_group, find_number, find_username, read_number,
    save_contact,
};
pub use call_log::read_with;
pub use content::{find_mentions, notice, preview, quote_text, quoted_thumbnail, read_card, read_forwarded, read_quoted, read_stored_call, read_stored_card, read_stored_file, read_wave};
pub use download::{MediaProblem, MediaRequest};
pub use forward::{ContactCard, Forward, forward};
pub use group::{Group, GroupChange, Member, load_group};
pub use history::request_history;
pub use media::{PictureSource, prepare_avatar};
pub use new_file::{Prepared, PreparedFile, prepare};
pub use message::{MessageChange, PinDuration, ReportedFrom};
pub use outbox::{SendResult, send_unsent};
pub use business::{Business, load_business};
pub use people::{load_about, load_blocked, load_security_code, set_blocked};
pub use profile::{Username, load_username, set_own_about, set_own_name, set_own_picture};
pub use read_marks::{mark_played, mark_read};
pub use session::run;
pub use write::{MessagePlace, FileToSend, TextToSend, write_file, write_text, write_voice};

use std::sync::Arc;

use whatsapp_rust::Client;

// What the connection tells the UI.
#[derive(Clone)]
pub enum Update {
    // first thing sent, lets the ui talk back
    Ready(tokio::sync::mpsc::Sender<Command>),
    Client(Arc<Client>),
    QrCode(String),
    Paired,
    // another number was linked, everything of the old one is gone
    AccountChanged,
    Connected,
    Disconnected,
    // whatsapp takes no presence without the name of the account
    OwnNameKnown,
    // something in the store is different now
    ChatsChanged,
    // a part of the chats arrives, with how much is there in percent when the phone tells
    HistoryStarted(Option<u32>),
    HistoryImported { is_complete: bool },
    // the phone sent older messages for the request with this id
    HistoryAnswered(String),
    // the profile picture of this id is new or gone
    AvatarChanged(String),
    // someone writes or records, or stopped doing so
    Activity(ActivityChange),
    // of someone i asked for, none when it is hidden from me
    Presence(String, Option<Presence>),
    NewMessage(Incoming),
    CallOffered(CallOffer),
    // the id of a call that does not ring any more
    CallWithdrawn(String),
    Stopped(StopReason),
    Closed,
}

// why there is no session. all of them leave the chats alone
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    CodeExpired,
    LinkingFailed,
    LoggedOut,
    OpenedElsewhere,
    Outdated,
    Banned { hours: u64 },
    CouldNotStart,
}

// the client has no Debug, iced asks for one on messages
impl std::fmt::Debug for Update {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Update")
    }
}

// A message that just arrived live, as opposed to history.
#[derive(Debug, Clone)]
pub struct Incoming {
    pub chat: String,
    pub title: String,
    pub body: String,
    pub muted: bool,
}

#[derive(Debug, Clone)]
pub enum Command {
    // whether i am in front of the app
    SetAvailable(bool),
    // what i do in this chat, none when i stopped
    TellActivity(String, Option<Activity>),
    // whether the presence of this person is of interest
    WatchPerson(String, bool),
    // drops the link of this device and shows a new code
    LinkAgain,
    // starts the session once more with the link it has
    Restart,
    Quit,
}
