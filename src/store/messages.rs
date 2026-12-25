use std::path::{Path, PathBuf};

use rusqlite::{Result, params};

use super::Store;
use super::contacts::{choose_name, resolve_id};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Failed,
    Sending,
    Sent,
    Delivered,
    Read,
}

impl Status {
    fn to_number(self) -> i64 {
        match self {
            Status::Failed => 0,
            Status::Sending => 1,
            Status::Sent => 2,
            Status::Delivered => 3,
            Status::Read => 4,
        }
    }

    fn from_number(number: i64) -> Self {
        match number {
            0 => Status::Failed,
            1 => Status::Sending,
            3 => Status::Delivered,
            4 => Status::Read,
            _ => Status::Sent,
        }
    }
}

/// A message on its way into the store.
#[derive(Debug, Clone)]
pub struct NewMessage {
    pub chat: String,
    pub id: String,
    pub sender: String,
    pub from_me: bool,
    pub text: String,
    pub sent_at: i64,
    pub status: Status,
    /// protobuf with the keys needed to download the image
    pub image: Option<Vec<u8>>,
}

/// A message as the UI shows it.
#[derive(Debug, Clone)]
pub struct Message {
    pub id: String,
    pub sender_name: String,
    pub from_me: bool,
    pub text: String,
    pub sent_at: i64,
    pub status: Status,
    pub has_image: bool,
    pub image_path: Option<PathBuf>,
}

/// What a read receipt needs to point at a message.
#[derive(Debug, Clone)]
pub struct UnreadMessage {
    pub id: String,
    pub address: String,
    pub sender: String,
}

impl Store {
    /// Returns false when the message was already stored.
    pub fn add_message(&self, message: &NewMessage) -> Result<bool> {
        let connection = self.lock();
        let chat = resolve_id(&connection, &message.chat)?;

        let added = connection.execute(
            "INSERT OR IGNORE INTO messages
                 (chat, id, address, sender, from_me, text, sent_at, status, image)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                chat,
                message.id,
                message.chat,
                message.sender,
                message.from_me,
                message.text,
                message.sent_at,
                message.status.to_number(),
                message.image,
            ],
        )?;

        Ok(added > 0)
    }

    /// The newest `limit` messages, oldest first.
    pub fn messages(&self, chat: &str, limit: u32) -> Result<Vec<Message>> {
        let connection = self.lock();

        let mut statement = connection.prepare_cached(
            "SELECT m.id, COALESCE(l.phone, m.sender), p.full_name, p.push_name, m.from_me,
                    m.text, m.sent_at, m.status, m.image IS NOT NULL, m.image_path
             FROM messages m
             LEFT JOIN id_links l ON l.lid = m.sender
             LEFT JOIN contacts p ON p.id = COALESCE(l.phone, m.sender)
             WHERE m.chat = ?1
             ORDER BY m.sent_at DESC, m.rowid DESC
             LIMIT ?2",
        )?;

        let rows = statement.query_map(params![chat, limit], |row| {
            let sender: String = row.get(1)?;
            let image_path: Option<String> = row.get(9)?;

            Ok(Message {
                id: row.get(0)?,
                sender_name: choose_name(&sender, None, row.get(2)?, row.get(3)?),
                from_me: row.get(4)?,
                text: row.get(5)?,
                sent_at: row.get(6)?,
                status: Status::from_number(row.get(7)?),
                has_image: row.get::<_, bool>(8)? || image_path.is_some(),
                image_path: image_path.map(PathBuf::from),
            })
        })?;

        let mut messages: Vec<Message> = rows.collect::<Result<_>>()?;
        messages.reverse();

        Ok(messages)
    }

    /// The newest incoming messages, as many as the chat counts as unread.
    pub fn unread_messages(&self, chat: &str) -> Result<Vec<UnreadMessage>> {
        let connection = self.lock();

        let mut statement = connection.prepare_cached(
            "SELECT id, address, sender FROM messages
             WHERE chat = ?1 AND from_me = 0
             ORDER BY sent_at DESC, rowid DESC
             LIMIT COALESCE((SELECT unread FROM chats WHERE id = ?1), 0)",
        )?;

        let rows = statement.query_map([chat], |row| {
            Ok(UnreadMessage {
                id: row.get(0)?,
                address: row.get(1)?,
                sender: row.get(2)?,
            })
        })?;

        rows.collect()
    }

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

    /// Swaps the temporary id for the one WhatsApp knows.
    pub fn finish_send(&self, chat: &str, local_id: &str, id: &str) -> Result<()> {
        self.lock().execute(
            "UPDATE messages SET id = ?3, status = ?4 WHERE chat = ?1 AND id = ?2",
            params![chat, local_id, id, Status::Sent.to_number()],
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
            "UPDATE messages SET text = ?5
             WHERE chat = ?1 AND id = ?2 AND from_me = ?4
               AND (from_me = 1 OR ?3 = COALESCE(
                   (SELECT phone FROM id_links WHERE lid = messages.sender), messages.sender))",
            params![chat, id, sender, from_me, text],
        )?;

        Ok(())
    }

    /// Same author rule as edit_message, also drops the image.
    pub fn delete_message(&self, chat: &str, id: &str, sender: &str, from_me: bool) -> Result<()> {
        let connection = self.lock();
        let chat = resolve_id(&connection, chat)?;
        let sender = resolve_id(&connection, sender)?;

        connection.execute(
            "UPDATE messages
             SET text = 'This message was deleted', image = NULL, image_path = NULL
             WHERE chat = ?1 AND id = ?2 AND from_me = ?4
               AND (from_me = 1 OR ?3 = COALESCE(
                   (SELECT phone FROM id_links WHERE lid = messages.sender), messages.sender))",
            params![chat, id, sender, from_me],
        )?;

        Ok(())
    }

    pub fn image_proto(&self, chat: &str, id: &str) -> Result<Option<Vec<u8>>> {
        self.lock().query_row(
            "SELECT image FROM messages WHERE chat = ?1 AND id = ?2",
            [chat, id],
            |row| row.get(0),
        )
    }

    pub fn set_image_path(&self, chat: &str, id: &str, path: &Path) -> Result<()> {
        self.lock().execute(
            "UPDATE messages SET image_path = ?3 WHERE chat = ?1 AND id = ?2",
            params![chat, id, path.to_string_lossy()],
        )?;

        Ok(())
    }
}
