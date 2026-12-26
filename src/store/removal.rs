use std::path::PathBuf;

use rusqlite::{Connection, OptionalExtension, Params, Result, params};

use super::Store;
use super::contacts::resolve_id;
use super::messages::{DELETED, Kind, Status};

impl Store {
    /// Disappearing messages whose time is over. Returns how many there were.
    pub fn remove_expired(&self, now: i64) -> Result<usize> {
        remove(&self.lock(), "expires_at <= ?1", [now])
    }

    pub fn remove_message(&self, chat: &str, id: &str) -> Result<()> {
        let connection = self.lock();
        let chat = resolve_id(&connection, chat)?;

        remove(&connection, "chat = ?1 AND id = ?2", params![chat, id])?;

        Ok(())
    }

    // out of sight until whatsapp deleted it too, also after a restart
    pub fn hide_messages(&self, chat: &str, ids: &[String]) -> Result<()> {
        self.set_hidden(chat, ids, true)
    }

    pub fn show_messages(&self, chat: &str, ids: &[String]) -> Result<()> {
        self.set_hidden(chat, ids, false)
    }

    fn set_hidden(&self, chat: &str, ids: &[String], is_hidden: bool) -> Result<()> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        let chat = resolve_id(&transaction, chat)?;

        for id in ids {
            let sent_at = transaction
                .query_row(
                    "UPDATE messages SET hidden = ?3 WHERE chat = ?1 AND id = ?2
                     RETURNING sent_at",
                    params![chat, id, is_hidden],
                    |row| row.get(0),
                )
                .optional()?;

            if let Some(sent_at) = sent_at {
                keep_chat_place(&transaction, &chat, sent_at)?;
            }
        }

        transaction.commit()
    }

    // the chat and the id of each
    pub fn hidden_messages(&self) -> Result<Vec<(String, String)>> {
        self.lock()
            .prepare_cached("SELECT chat, id FROM messages WHERE hidden = 1")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect()
    }

    // returns false for a message that whatsapp already has
    pub fn remove_unsent(&self, chat: &str, id: &str) -> Result<bool> {
        let connection = self.lock();
        let chat = resolve_id(&connection, chat)?;

        let removed_count = remove(
            &connection,
            "chat = ?1 AND id = ?2 AND from_me = 1 AND status < ?3",
            params![chat, id, Status::Sent.to_number()],
        )?;

        Ok(removed_count > 0)
    }

    /// Everything in a chat up to that second, the chat itself keeps its name and settings.
    pub fn clear_chat(&self, chat: &str, until: i64, with_starred: bool) -> Result<()> {
        let connection = self.lock();
        let chat = resolve_id(&connection, chat)?;

        remove(
            &connection,
            "chat = ?1 AND sent_at <= ?2 AND (?3 OR starred = 0)",
            params![chat, until, with_starred],
        )?;

        connection.execute(
            "DELETE FROM system_messages WHERE chat = ?1 AND sent_at <= ?2",
            params![chat, until],
        )?;

        connection.execute(
            "UPDATE chats SET unread = 0, marked_unread = 0, mentions = 0 WHERE id = ?1",
            [chat],
        )?;

        Ok(())
    }

    // like clear_chat, and it leaves the list unless something newer arrived
    pub fn delete_chat(&self, chat: &str, until: i64) -> Result<()> {
        self.clear_chat(chat, until, true)?;

        let connection = self.lock();
        let chat = resolve_id(&connection, chat)?;

        connection.execute(
            "UPDATE chats SET emptied_at = 0, pinned = 0, archived = 0
             WHERE id = ?1 AND NOT EXISTS (SELECT 1 FROM messages WHERE chat = ?1)",
            [chat],
        )?;

        Ok(())
    }
}

// takes the files along, they would stay on the disk for ever
fn remove(connection: &Connection, which: &str, values: impl Params) -> Result<usize> {
    // the lock on the connection makes sure that this is the only one
    let transaction = connection.unchecked_transaction()?;
    let removed = delete_rows(&transaction, which, values)?;

    for message in &removed {
        for table in ["reactions", "receipts"] {
            transaction.execute(
                &format!("DELETE FROM {table} WHERE chat = ?1 AND message = ?2"),
                [&message.chat, &message.id],
            )?;
        }

        keep_chat_place(&transaction, &message.chat, message.sent_at)?;
    }

    transaction.commit()?;

    let removed_count = removed.len();

    for path in removed.into_iter().filter_map(|message| message.path) {
        remove_file(path);
    }

    Ok(removed_count)
}

struct RemovedMessage {
    chat: String,
    id: String,
    sent_at: i64,
    // none when it had no file
    path: Option<PathBuf>,
}

fn delete_rows(
    connection: &Connection,
    which: &str,
    values: impl Params,
) -> Result<Vec<RemovedMessage>> {
    let mut statement = connection.prepare(&format!(
        "DELETE FROM messages WHERE {which} RETURNING chat, id, sent_at, image_path"
    ))?;

    let rows = statement.query_map(values, |row| {
        Ok(RemovedMessage {
            chat: row.get(0)?,
            id: row.get(1)?,
            sent_at: row.get(2)?,
            path: row.get::<_, Option<String>>(3)?.map(PathBuf::from),
        })
    })?;

    rows.collect()
}

pub fn remove_file(path: PathBuf) {
    if let Err(error) = std::fs::remove_file(path)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        log::warn!("failed to remove a file: {error}");
    }
}

// the chat stays where it was in the list, even without a message
fn keep_chat_place(connection: &Connection, chat: &str, sent_at: i64) -> Result<()> {
    connection.execute(
        "INSERT INTO chats (id, emptied_at) VALUES (?1, ?2)
         ON CONFLICT (id) DO UPDATE SET emptied_at = MAX(emptied_at, ?2)",
        params![chat, sent_at],
    )?;

    Ok(())
}

// only the note that there was a message stays. returns the file that nobody needs any more
pub fn mark_deleted(connection: &Connection, row: i64) -> Result<Option<PathBuf>> {
    let path = read_path(connection, row)?;

    connection.execute(
        "UPDATE messages
         SET text = ?2, kind = 0, image = NULL, image_path = NULL, proto = NULL,
             media_width = NULL, media_height = NULL, quote_id = NULL,
             quote_sender = NULL, quote_text = NULL, starred = 0, edited = 0,
             pinned_until = 0
         WHERE rowid = ?1",
        params![row, DELETED],
    )?;
    forget_file_facts(connection, row)?;

    Ok(path)
}

// none when the file was never downloaded
fn read_path(connection: &Connection, row: i64) -> Result<Option<PathBuf>> {
    let path: Option<String> =
        connection.query_row("SELECT image_path FROM messages WHERE rowid = ?1", [row], |row| {
            row.get(0)
        })?;

    Ok(path.map(PathBuf::from))
}

// apart from the rest, an earlier migration forgets files before these columns exist
pub fn forget_file_facts(connection: &Connection, row: i64) -> Result<()> {
    connection.execute(
        "UPDATE messages SET file_name = NULL, file_size = NULL, seconds = NULL, pages = NULL,
             wave = NULL
         WHERE rowid = ?1",
        [row],
    )?;

    Ok(())
}

pub fn forget_view_once(connection: &Connection, row: i64) -> Result<()> {
    if let Some(path) = read_path(connection, row)? {
        remove_file(path);
    }

    connection.execute(
        "UPDATE messages
         SET kind = ?2, text = '', proto = NULL, image = NULL, image_path = NULL,
             media_width = NULL, media_height = NULL
         WHERE rowid = ?1",
        params![row, Kind::ViewOnce.to_number()],
    )?;

    Ok(())
}
