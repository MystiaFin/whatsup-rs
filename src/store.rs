mod chats;
mod contacts;
mod messages;

pub use chats::Chat;
pub use messages::{Message, NewMessage, Status};

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use rusqlite::{Connection, Result};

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

/// Local copy of the chats. WhatsApp only sends history once, at pairing.
pub struct Store {
    connection: Mutex<Connection>,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let connection = Connection::open(path)?;

        // lets the ui read while a history sync is writing
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.execute_batch(SCHEMA)?;

        Ok(Self {
            connection: Mutex::new(connection),
        })
    }

    pub fn clear(&self) -> Result<()> {
        self.lock().execute_batch(
            "DELETE FROM messages;
             DELETE FROM chats;
             DELETE FROM contacts;
             DELETE FROM id_links;",
        )
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        // sqlite rolls back half-done work, so a poisoned lock is still safe to use
        self.connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open_empty() -> Store {
        Store::open(Path::new(":memory:")).expect("failed to open test store")
    }

    fn message(chat: &str, id: &str, sent_at: i64) -> NewMessage {
        NewMessage {
            chat: chat.into(),
            id: id.into(),
            sender: chat.into(),
            from_me: false,
            text: format!("text of {id}"),
            sent_at,
            status: Status::Sent,
            image: None,
        }
    }

    #[test]
    fn same_message_is_only_stored_once() {
        let store = open_empty();
        let hello = message("1@s.whatsapp.net", "A", 10);

        assert!(store.add_message(&hello).unwrap());
        assert!(!store.add_message(&hello).unwrap());
        assert_eq!(store.messages("1@s.whatsapp.net", 50).unwrap().len(), 1);
    }

    #[test]
    fn linking_ids_merges_both_chats() {
        let store = open_empty();
        store.add_message(&message("9@lid", "A", 10)).unwrap();
        store.add_unread("9@lid").unwrap();
        store
            .add_message(&message("1@s.whatsapp.net", "B", 20))
            .unwrap();
        store.set_full_name("9@lid", "Budi").unwrap();

        store.link_ids("9@lid", "1@s.whatsapp.net").unwrap();
        store.add_message(&message("9@lid", "C", 30)).unwrap();

        let chats = store.chats().unwrap();
        assert_eq!(chats.len(), 1);
        assert_eq!(chats[0].id, "1@s.whatsapp.net");
        assert_eq!(chats[0].name, "Budi");
        assert_eq!(chats[0].unread, 1);
        assert_eq!(chats[0].last_text, "text of C");
        assert_eq!(store.messages("1@s.whatsapp.net", 50).unwrap().len(), 3);
    }

    #[test]
    fn status_never_goes_backwards() {
        let store = open_empty();
        let mut mine = message("1@s.whatsapp.net", "A", 10);
        mine.from_me = true;
        store.add_message(&mine).unwrap();

        store
            .raise_status("1@s.whatsapp.net", "A", Status::Read)
            .unwrap();
        store
            .raise_status("1@s.whatsapp.net", "A", Status::Delivered)
            .unwrap();

        let messages = store.messages("1@s.whatsapp.net", 50).unwrap();
        assert_eq!(messages[0].status, Status::Read);
    }

    #[test]
    fn only_the_author_can_change_a_message() {
        let store = open_empty();
        let group = "5@g.us";
        let mut original = message(group, "A", 10);
        original.sender = "1@s.whatsapp.net".into();
        store.add_message(&original).unwrap();

        store
            .edit_message(group, "A", "2@s.whatsapp.net", false, "fake")
            .unwrap();
        assert_eq!(store.messages(group, 50).unwrap()[0].text, "text of A");

        store
            .edit_message(group, "A", "1@s.whatsapp.net", false, "real")
            .unwrap();
        assert_eq!(store.messages(group, 50).unwrap()[0].text, "real");
    }

    #[test]
    fn failed_sends_are_marked_after_a_restart() {
        let store = open_empty();
        let mut mine = message("1@s.whatsapp.net", "local-1", 10);
        mine.from_me = true;
        mine.status = Status::Sending;
        store.add_message(&mine).unwrap();

        store.fail_unfinished_sends().unwrap();

        let messages = store.messages("1@s.whatsapp.net", 50).unwrap();
        assert_eq!(messages[0].status, Status::Failed);
    }
}
