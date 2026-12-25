use std::path::{Path, PathBuf};

use rusqlite::{OptionalExtension, Result, params};

use super::super::Store;
use super::super::contacts::resolve_id;
use super::super::removal::remove_file;
use super::{DELETED, Kind, MediaSource, SAME_AUTHOR, Status};

impl Store {
    pub fn raise_status(&self, chat: &str, id: &str, status: Status) -> Result<()> {
        let connection = self.lock();
        let chat = resolve_id(&connection, chat)?;

        connection.execute(
            "UPDATE messages SET status = MAX(status, ?3)
             WHERE chat = ?1 AND id = ?2 AND from_me = 1",
            params![chat, id, status.to_number()],
        )?;

        Ok(())
    }

    /// Swaps the temporary id for the one WhatsApp knows, `proto` is what was sent.
    pub fn finish_send(
        &self,
        chat: &str,
        local_id: &str,
        id: &str,
        proto: &[u8],
        timer: Option<u32>,
    ) -> Result<()> {
        self.lock().execute(
            "UPDATE messages SET id = ?3, status = ?4, proto = ?5, expires_at = sent_at + ?6
             WHERE chat = ?1 AND id = ?2",
            params![chat, local_id, id, Status::Sent.to_number(), proto, timer],
        )?;

        Ok(())
    }

    pub fn fail_send(&self, chat: &str, local_id: &str) -> Result<()> {
        self.lock().execute(
            "UPDATE messages SET status = ?3 WHERE chat = ?1 AND id = ?2",
            params![chat, local_id, Status::Failed.to_number()],
        )?;

        Ok(())
    }

    /// Nothing is being sent right after a start, so leftovers never arrived.
    pub fn fail_unfinished_sends(&self) -> Result<()> {
        self.lock().execute(
            "UPDATE messages SET status = ?1 WHERE status = ?2",
            params![Status::Failed.to_number(), Status::Sending.to_number()],
        )?;

        Ok(())
    }

    /// Does nothing unless the change comes from the author of the message.
    pub fn edit_message(
        &self,
        chat: &str,
        id: &str,
        sender: &str,
        from_me: bool,
        text: &str,
    ) -> Result<()> {
        let connection = self.lock();
        let chat = resolve_id(&connection, chat)?;
        let sender = resolve_id(&connection, sender)?;

        connection.execute(
            &format!(
                "UPDATE messages SET text = ?5, edited = 1
                 WHERE chat = ?1 AND id = ?2 AND from_me = ?4 AND {SAME_AUTHOR}"
            ),
            params![chat, id, sender, from_me, text],
        )?;

        Ok(())
    }

    /// Same author rule as edit_message, also drops the file.
    pub fn delete_message(&self, chat: &str, id: &str, sender: &str, from_me: bool) -> Result<()> {
        let connection = self.lock();
        let chat = resolve_id(&connection, chat)?;
        let sender = resolve_id(&connection, sender)?;

        let path = connection
            .query_row(
                &format!(
                    "SELECT image_path FROM messages
                     WHERE chat = ?1 AND id = ?2 AND from_me = ?4 AND {SAME_AUTHOR}"
                ),
                params![chat, id, sender, from_me],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten();

        connection.execute(
            &format!(
                "UPDATE messages
                 SET text = ?5, kind = 0, image = NULL, image_path = NULL, proto = NULL,
                     media_width = NULL, media_height = NULL, quote_id = NULL,
                     quote_sender = NULL, quote_text = NULL, starred = 0, edited = 0,
                     pinned_until = 0
                 WHERE chat = ?1 AND id = ?2 AND from_me = ?4 AND {SAME_AUTHOR}"
            ),
            params![chat, id, sender, from_me, DELETED],
        )?;

        if let Some(path) = path {
            remove_file(path.into());
        }

        Ok(())
    }

    pub fn set_starred(&self, chat: &str, id: &str, is_starred: bool) -> Result<()> {
        let connection = self.lock();
        let chat = resolve_id(&connection, chat)?;

        connection.execute(
            "UPDATE messages SET starred = ?3 WHERE chat = ?1 AND id = ?2",
            params![chat, id, is_starred],
        )?;

        Ok(())
    }

    /// Unix seconds, 0 takes the pin away.
    pub fn set_pinned_until(&self, chat: &str, id: &str, until: i64) -> Result<()> {
        let connection = self.lock();
        let chat = resolve_id(&connection, chat)?;

        connection.execute(
            "UPDATE messages SET pinned_until = ?3 WHERE chat = ?1 AND id = ?2",
            params![chat, id, until],
        )?;

        Ok(())
    }

    /// A disappearing message that someone kept stays until they take that back.
    pub fn set_kept(&self, chat: &str, id: &str, is_kept: bool) -> Result<()> {
        let connection = self.lock();
        let chat = resolve_id(&connection, chat)?;

        connection.execute(
            "UPDATE messages SET expires_at = CASE WHEN ?3 THEN NULL
                 ELSE sent_at + NULLIF((SELECT timer FROM chats WHERE id = ?1), 0) END
             WHERE chat = ?1 AND id = ?2",
            params![chat, id, is_kept],
        )?;

        Ok(())
    }

    pub fn media_source(&self, chat: &str, id: &str) -> Result<MediaSource> {
        self.lock().query_row(
            "SELECT kind, image, image_path, sent_at FROM messages WHERE chat = ?1 AND id = ?2",
            [chat, id],
            |row| {
                Ok(MediaSource {
                    kind: Kind::from_number(row.get(0)?),
                    proto: row.get(1)?,
                    path: row.get::<_, Option<String>>(2)?.map(PathBuf::from),
                    sent_at: row.get(3)?,
                })
            },
        )
    }

    pub fn set_media_path(&self, chat: &str, id: &str, path: &Path) -> Result<()> {
        self.lock().execute(
            "UPDATE messages SET image_path = ?3 WHERE chat = ?1 AND id = ?2",
            params![chat, id, path.to_string_lossy()],
        )?;

        Ok(())
    }
}
