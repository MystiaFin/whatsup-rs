use std::path::{Path, PathBuf};

use rusqlite::{OptionalExtension, Result, params};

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

    pub fn from_number(number: i64) -> Self {
        match number {
            0 => Status::Failed,
            1 => Status::Sending,
            3 => Status::Delivered,
            4 => Status::Read,
            _ => Status::Sent,
        }
    }
}

/// Text of a message its author took back.
pub const DELETED: &str = "This message was deleted";

/// What a message is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Photo,
    Sticker,
    /// a vector animation the app has no renderer for
    LottieSticker,
}

impl Kind {
    fn to_number(self) -> i64 {
        match self {
            Kind::Text => 0,
            Kind::Photo => 1,
            Kind::Sticker => 2,
            Kind::LottieSticker => 3,
        }
    }

    // 4 to 8 are kept for video, gif, voice, audio and documents
    pub fn from_number(number: i64) -> Self {
        match number {
            1 => Kind::Photo,
            2 => Kind::Sticker,
            3 => Kind::LottieSticker,
            _ => Kind::Text,
        }
    }
}

/// A file that belongs to a message.
#[derive(Debug, Clone, PartialEq)]
pub struct Media {
    pub kind: Kind,
    /// protobuf with the keys needed to download the file, None for one sent from here
    pub proto: Option<Vec<u8>>,
    pub width: Option<u32>,
    pub height: Option<u32>,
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
    pub media: Option<Media>,
}

/// A message as the UI shows it.
#[derive(Debug, Clone)]
pub struct Message {
    /// stays the same when the message gets its final id
    pub row: i64,
    pub id: String,
    pub sender: String,
    pub sender_name: String,
    pub from_me: bool,
    pub text: String,
    pub sent_at: i64,
    pub status: Status,
    pub kind: Kind,
    /// false when there are no keys, so the file can never be downloaded
    pub has_media: bool,
    pub media_path: Option<PathBuf>,
    pub media_size: Option<(u32, u32)>,
}

impl Message {
    pub fn is_deleted(&self) -> bool {
        self.kind == Kind::Text && self.text == DELETED
    }
}

/// What a read receipt needs to point at a message.
#[derive(Debug, Clone)]
pub struct UnreadMessage {
    pub id: String,
    pub address: String,
    pub sender: String,
}

/// Where the file of a message can come from.
#[derive(Debug)]
pub struct MediaSource {
    pub kind: Kind,
    pub proto: Option<Vec<u8>>,
    pub path: Option<PathBuf>,
}

impl Store {
    /// Returns false when the message was already stored.
    pub fn add_message(&self, message: &NewMessage) -> Result<bool> {
        let connection = self.lock();
        let chat = resolve_id(&connection, &message.chat)?;

        let media = message.media.as_ref();
        let kind = media.map_or(Kind::Text, |media| media.kind);
        let proto = media.and_then(|media| media.proto.as_ref());
        let width = media.and_then(|media| media.width);
        let height = media.and_then(|media| media.height);

        // the image columns are older than the other kinds, they hold the file of any kind
        let added = connection.execute(
            "INSERT OR IGNORE INTO messages
                 (chat, id, address, sender, from_me, text, sent_at, status,
                  image, kind, media_width, media_height)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                chat,
                message.id,
                message.chat,
                message.sender,
                message.from_me,
                message.text,
                message.sent_at,
                message.status.to_number(),
                proto,
                kind.to_number(),
                width,
                height,
            ],
        )?;

        let is_sticker = matches!(kind, Kind::Sticker | Kind::LottieSticker);

        if added == 0 && is_sticker && proto.is_some() {
            let sender = resolve_id(&connection, &message.sender)?;

            // earlier versions threw the sticker keys away, history can bring them back
            connection.execute(
                "UPDATE messages
                 SET kind = ?5, image = ?6, media_width = ?7, media_height = ?8, text = ?9
                 WHERE chat = ?1 AND id = ?2 AND from_me = ?4 AND kind = 2 AND image IS NULL
                   AND (from_me = 1 OR ?3 = COALESCE(
                       (SELECT phone FROM id_links WHERE lid = messages.sender), messages.sender))",
                params![
                    chat,
                    message.id,
                    sender,
                    message.from_me,
                    kind.to_number(),
                    proto,
                    width,
                    height,
                    message.text,
                ],
            )?;
        }

        Ok(added > 0)
    }

    /// The newest `limit` messages, oldest first. With a row they end there instead.
    pub fn messages(&self, chat: &str, limit: u32, until: Option<i64>) -> Result<Vec<Message>> {
        let connection = self.lock();

        let mut statement = connection.prepare_cached(
            "SELECT m.id, COALESCE(l.phone, m.sender), p.full_name, p.push_name, m.from_me,
                    m.text, m.sent_at, m.status, m.image IS NOT NULL, m.image_path,
                    m.rowid, m.kind, m.media_width, m.media_height
             FROM messages m
             LEFT JOIN id_links l ON l.lid = m.sender
             LEFT JOIN contacts p ON p.id = COALESCE(l.phone, m.sender)
             WHERE m.chat = ?1
               AND (m.sent_at, m.rowid) <= (
                   COALESCE((SELECT sent_at FROM messages WHERE rowid = ?3), 9223372036854775807),
                   COALESCE(?3, 9223372036854775807))
             ORDER BY m.sent_at DESC, m.rowid DESC
             LIMIT ?2",
        )?;

        let rows = statement.query_map(params![chat, limit, until], |row| {
            let sender: String = row.get(1)?;
            let media_path: Option<String> = row.get(9)?;
            let width: Option<u32> = row.get(12)?;
            let height: Option<u32> = row.get(13)?;

            Ok(Message {
                row: row.get(10)?,
                id: row.get(0)?,
                sender_name: choose_name(&sender, None, row.get(2)?, row.get(3)?),
                sender,
                from_me: row.get(4)?,
                text: row.get(5)?,
                sent_at: row.get(6)?,
                status: Status::from_number(row.get(7)?),
                kind: Kind::from_number(row.get(11)?),
                has_media: row.get(8)?,
                media_path: media_path.map(PathBuf::from),
                media_size: width.zip(height),
            })
        })?;

        let mut messages: Vec<Message> = rows.collect::<Result<_>>()?;
        messages.reverse();

        Ok(messages)
    }

    pub fn message_row(&self, chat: &str, id: &str) -> Result<Option<i64>> {
        self.lock()
            .query_row(
                "SELECT rowid FROM messages WHERE chat = ?1 AND id = ?2",
                [chat, id],
                |row| row.get(0),
            )
            .optional()
    }

    /// The row that many messages later, None when the newest message is not further away.
    pub fn later_row(&self, chat: &str, row: i64, count: u32) -> Result<Option<i64>> {
        let connection = self.lock();

        let mut statement = connection.prepare_cached(
            "SELECT rowid FROM messages
             WHERE chat = ?1 AND (sent_at, rowid) > (
                 (SELECT sent_at FROM messages WHERE rowid = ?2), ?2)
             ORDER BY sent_at, rowid
             LIMIT ?3",
        )?;

        let rows = statement.query_map(params![chat, row, count + 1], |row| row.get(0))?;
        let later: Vec<i64> = rows.collect::<Result<_>>()?;

        if later.len() <= count as usize {
            return Ok(None);
        }

        Ok(later.get(count as usize - 1).copied())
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

    /// Same author rule as edit_message, also drops the file.
    pub fn delete_message(&self, chat: &str, id: &str, sender: &str, from_me: bool) -> Result<()> {
        let connection = self.lock();
        let chat = resolve_id(&connection, chat)?;
        let sender = resolve_id(&connection, sender)?;

        connection.execute(
            "UPDATE messages
             SET text = ?5, kind = 0, image = NULL, image_path = NULL,
                 media_width = NULL, media_height = NULL
             WHERE chat = ?1 AND id = ?2 AND from_me = ?4
               AND (from_me = 1 OR ?3 = COALESCE(
                   (SELECT phone FROM id_links WHERE lid = messages.sender), messages.sender))",
            params![chat, id, sender, from_me, DELETED],
        )?;

        Ok(())
    }

    pub fn media_source(&self, chat: &str, id: &str) -> Result<MediaSource> {
        self.lock().query_row(
            "SELECT kind, image, image_path FROM messages WHERE chat = ?1 AND id = ?2",
            [chat, id],
            |row| {
                Ok(MediaSource {
                    kind: Kind::from_number(row.get(0)?),
                    proto: row.get(1)?,
                    path: row.get::<_, Option<String>>(2)?.map(PathBuf::from),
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
