mod account;
mod avatars;
mod calls;
mod chats;
mod contacts;
mod favorites;
mod groups;
mod history;
mod link;
mod mentions;
mod messages;
mod migrate;
mod reactions;
mod receipts;
mod removal;
mod search;
mod settings;

pub use avatars::SavedAvatar;
pub use calls::{Call, CallOutcome, NewCall};
pub use chats::{Chat, LastMessage};
pub use contacts::Contact;
pub use groups::CommonGroup;
pub use history::{HistoryAnchor, HistoryPart, SavedSticker};
pub use mentions::Mentioned;
pub use messages::{
    CardPicture, Collection, LinkCard, Viewable,
    DELETED, DELETED_BY_ME, FileFacts, Kind, ME, Media, MediaSource, Message, NewMessage, Original, PinnedMessage, Quote, ShownQuote,
    Sent, Status, Target, UnreadMessage,
};
pub use reactions::{Reaction, Reactor};
pub use receipts::{Receiver, Seen};
pub use search::Hit;
pub use settings::{APP_LOCK, APP_LOCK_SECONDS, NOTIFICATIONS, OWN_NUMBER, RESYNC_CHATS, RECENT_EMOJIS, SKIN_TONE, THEME};

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use rusqlite::{Connection, Result};

// The first version of the file, migrate.rs adds the rest.
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS chats (
    id          TEXT PRIMARY KEY,
    name        TEXT,
    unread      INTEGER NOT NULL DEFAULT 0,
    muted_until INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS contacts (
    id        TEXT PRIMARY KEY,
    full_name TEXT,
    push_name TEXT
);

-- whatsapp gives one person two ids: a phone number and a private 'lid'
CREATE TABLE IF NOT EXISTS id_links (
    lid   TEXT PRIMARY KEY,
    phone TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS messages (
    chat       TEXT NOT NULL,
    id         TEXT NOT NULL,
    address    TEXT NOT NULL,
    sender     TEXT NOT NULL,
    from_me    INTEGER NOT NULL,
    text       TEXT NOT NULL,
    sent_at    INTEGER NOT NULL,
    status     INTEGER NOT NULL,
    image      BLOB,
    image_path TEXT,
    PRIMARY KEY (chat, id)
);

CREATE INDEX IF NOT EXISTS messages_by_time ON messages (chat, sent_at);
";

// Local copy of the chats. WhatsApp only sends history once, at pairing.
pub struct Store {
    connection: Mutex<Connection>,
    // counts up when the device is linked again
    account: tokio::sync::RwLock<u64>,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let mut connection = Connection::open(path)?;

        // lets the ui read while a history sync is writing
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.execute_batch(SCHEMA)?;
        migrate::run(&mut connection)?;
        migrate::repair_photos(&connection)?;

        Ok(Self {
            connection: Mutex::new(connection),
            account: tokio::sync::RwLock::new(0),
        })
    }

    pub fn clear(&self) -> Result<()> {
        // how the app looks has nothing to do with the account
        let mut connection = self.lock();
        let transaction = connection.transaction()?;

        transaction.execute_batch(
            "DELETE FROM messages;
             DELETE FROM chats;
             DELETE FROM contacts;
             DELETE FROM id_links;
             DELETE FROM avatars;
             DELETE FROM reactions;
             DELETE FROM receipts;
             DELETE FROM history_parts;
             DELETE FROM system_messages;
             DELETE FROM saved_stickers;
             DELETE FROM calls;
             DELETE FROM favorites;
             DELETE FROM group_members;
             DELETE FROM settings WHERE name NOT IN ('theme', 'notifications');",
        )?;

        transaction.commit()
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        // sqlite rolls back half-done work, so a poisoned lock is still safe to use
        self.connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests;
