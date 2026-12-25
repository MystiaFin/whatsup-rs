use rusqlite::{OptionalExtension, Result, params};

use super::Store;
use super::contacts::resolve_id;
use super::messages::Status;

// after that a part is broken for good
const MOST_TRIES: u32 = 3;

// a piece of the history as the phone sent it. it comes only once, so it is kept until all of
// it is in the store
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryPart {
    pub sync_type: i32,
    // unpacked, in bytes
    pub size: usize,
    // packed
    pub payload: Vec<u8>,
}

// the message the phone counts back from when it is asked for older ones
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryAnchor {
    pub address: String,
    pub id: String,
    pub from_me: bool,
    // unix seconds
    pub sent_at: i64,
}

// a sticker the user sent or marked, for the picker
#[derive(Debug, Clone, PartialEq)]
pub struct SavedSticker {
    pub file_hash: Vec<u8>,
    pub is_favorite: bool,
    // unix seconds
    pub used_at: i64,
    // whatsapp's own order
    pub weight: f64,
    pub proto: Vec<u8>,
}

impl Store {
    // returns its id, also when the same part is already there
    pub fn keep_history_part(&self, part: &HistoryPart) -> Result<i64> {
        let connection = self.lock();

        let known_id = connection
            .query_row("SELECT id FROM history_parts WHERE payload = ?1", [&part.payload], |row| {
                row.get(0)
            })
            .optional()?;

        if let Some(id) = known_id {
            return Ok(id);
        }

        connection.execute(
            "INSERT INTO history_parts (sync_type, size, payload) VALUES (?1, ?2, ?3)",
            params![part.sync_type, part.size as i64, part.payload],
        )?;

        Ok(connection.last_insert_rowid())
    }

    pub fn forget_history_part(&self, id: i64) -> Result<()> {
        self.lock()
            .execute("DELETE FROM history_parts WHERE id = ?1", [id])?;

        Ok(())
    }

    // what was not finished before the app closed, oldest first
    pub fn unfinished_history_parts(&self) -> Result<Vec<i64>> {
        let connection = self.lock();

        connection.execute("DELETE FROM history_parts WHERE tries >= ?1", [MOST_TRIES])?;

        connection
            .prepare("SELECT id FROM history_parts ORDER BY id")?
            .query_map([], |row| row.get(0))?
            .collect()
    }

    // none when it is finished. counts the try before it starts, a crash counts too
    pub fn retry_history_part(&self, id: i64) -> Result<Option<HistoryPart>> {
        let connection = self.lock();

        connection.execute("UPDATE history_parts SET tries = tries + 1 WHERE id = ?1", [id])?;

        connection
            .query_row(
                "SELECT sync_type, size, payload FROM history_parts WHERE id = ?1",
                [id],
                |row| {
                    Ok(HistoryPart {
                        sync_type: row.get(0)?,
                        size: row.get::<_, i64>(1)? as usize,
                        payload: row.get(2)?,
                    })
                },
            )
            .optional()
    }

    // someone joined, a name changed. kept as it came until the app can show it
    pub fn add_system_message(&self, chat: &str, id: &str, sent_at: i64, proto: &[u8]) -> Result<()> {
        let connection = self.lock();
        let chat = resolve_id(&connection, chat)?;

        connection.execute(
            "INSERT OR IGNORE INTO system_messages (chat, id, sent_at, proto)
             VALUES (?1, ?2, ?3, ?4)",
            params![chat, id, sent_at, proto],
        )?;

        Ok(())
    }

    pub fn save_sticker(&self, sticker: &SavedSticker) -> Result<()> {
        self.lock().execute(
            "INSERT INTO saved_stickers (file_hash, favorite, used_at, weight, proto)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (file_hash) DO UPDATE SET
                 favorite = MAX(favorite, excluded.favorite),
                 used_at = MAX(used_at, excluded.used_at),
                 weight = MAX(weight, excluded.weight),
                 proto = excluded.proto",
            params![
                sticker.file_hash,
                sticker.is_favorite,
                sticker.used_at,
                sticker.weight,
                sticker.proto,
            ],
        )?;

        Ok(())
    }

    pub fn add_call(&self, id: &str, started_at: i64, proto: &[u8]) -> Result<()> {
        self.lock().execute(
            "INSERT OR REPLACE INTO calls (id, started_at, proto) VALUES (?1, ?2, ?3)",
            params![id, started_at, proto],
        )?;

        Ok(())
    }

    // the first message the phone also knows
    pub fn oldest_message(&self, chat: &str) -> Result<Option<HistoryAnchor>> {
        self.lock()
            .query_row(
                "SELECT address, id, from_me, sent_at FROM messages
                 WHERE chat = ?1 AND status >= ?2
                 ORDER BY sent_at, rowid
                 LIMIT 1",
                params![chat, Status::Sent.to_number()],
                |row| {
                    Ok(HistoryAnchor {
                        address: row.get(0)?,
                        id: row.get(1)?,
                        from_me: row.get(2)?,
                        sent_at: row.get(3)?,
                    })
                },
            )
            .optional()
    }

    // messages an earlier version kept only a part of
    #[cfg(test)]
    pub fn count_incomplete_messages(&self) -> u32 {
        self.lock()
            .query_row(
                "SELECT COUNT(*) FROM messages
                 WHERE proto IS NULL OR (kind IN (2, 3) AND image IS NULL)",
                [],
                |row| row.get(0),
            )
            .expect("failed to count")
    }

    // counts what is kept without a view
    #[cfg(test)]
    pub fn count_rows(&self, table: &str) -> u32 {
        self.lock()
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row.get(0))
            .expect("failed to count")
    }

    // thousands of messages follow, the disk need not confirm each of them. what a power cut
    // takes is imported once more, because the part is still kept
    pub fn write_many<T>(&self, work: impl FnOnce() -> T) -> T {
        self.set_synchronous("NORMAL");
        let result = work();
        self.set_synchronous("FULL");

        result
    }

    fn set_synchronous(&self, mode: &str) {
        let connection = self.lock();

        // before that the disk has not confirmed what was written
        if mode == "FULL"
            && let Err(error) = connection.pragma_update(None, "wal_checkpoint", "PASSIVE")
        {
            log::warn!("failed to write the history to the disk: {error}");
        }

        if let Err(error) = connection.pragma_update(None, "synchronous", mode) {
            log::warn!("failed to change how the store writes: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn a_part_stays_until_it_is_finished_or_broken() {
        let store = Store::open(Path::new(":memory:")).expect("failed to open store");
        let part = HistoryPart {
            sync_type: 3,
            size: 10,
            payload: vec![1, 2, 3],
        };

        let other = HistoryPart {
            payload: vec![4],
            ..part.clone()
        };

        let first = store.keep_history_part(&part).expect("failed to keep");
        let second = store.keep_history_part(&other).expect("failed to keep");
        assert_eq!(store.keep_history_part(&part), Ok(first));

        store.forget_history_part(first).expect("failed to forget");

        for _ in 0..MOST_TRIES {
            assert_eq!(store.unfinished_history_parts(), Ok(vec![second]));
            assert_eq!(store.retry_history_part(second), Ok(Some(other.clone())));
        }

        assert_eq!(store.unfinished_history_parts(), Ok(Vec::new()));
    }

    #[test]
    fn the_store_is_careful_again_after_many_writes() {
        let store = Store::open(Path::new(":memory:")).expect("failed to open store");
        let read_mode = || -> i64 {
            store
                .lock()
                .pragma_query_value(None, "synchronous", |row| row.get(0))
                .expect("failed to read")
        };

        assert_eq!(store.write_many(read_mode), 1);
        assert_eq!(read_mode(), 2);
    }
}
