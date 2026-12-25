use std::path::PathBuf;

use rusqlite::{Connection, Params, Result, params};

use super::Store;
use super::contacts::resolve_id;
use super::messages::Kind;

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
            "UPDATE chats SET unread = 0, marked_unread = 0, mentions = 0 WHERE id = ?1",
            [chat],
        )?;

        Ok(())
    }
}

/// Takes the files along, they would stay on the disk for ever.
fn remove(connection: &Connection, which: &str, values: impl Params) -> Result<usize> {
    let mut statement = connection.prepare(&format!(
        "DELETE FROM messages WHERE {which} RETURNING chat, id, image_path"
    ))?;

    let rows = statement.query_map(values, |row| {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?))
    })?;
    let removed: Vec<(String, String, Option<String>)> = rows.collect::<Result<_>>()?;

    for (chat, id, path) in &removed {
        for table in ["reactions", "receipts"] {
            connection.execute(
                &format!("DELETE FROM {table} WHERE chat = ?1 AND message = ?2"),
                [chat, id],
            )?;
        }

        if let Some(path) = path {
            remove_file(path.into());
        }
    }

    Ok(removed.len())
}

pub fn remove_file(path: PathBuf) {
    if let Err(error) = std::fs::remove_file(path)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        log::warn!("failed to remove a file: {error}");
    }
}

/// Keeps the message but nothing that shows what was in it.
pub fn forget_view_once(connection: &Connection, row: i64) -> Result<()> {
    let path: Option<String> =
        connection.query_row("SELECT image_path FROM messages WHERE rowid = ?1", [row], |row| {
            row.get(0)
        })?;

    if let Some(path) = path {
        remove_file(path.into());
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
