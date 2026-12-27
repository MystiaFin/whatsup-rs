pub mod add;
mod change;
mod collection;
mod facts;
mod target;
mod unsent;

pub use collection::Collection;
pub use facts::FileFacts;
pub use target::{Original, PinnedMessage, Target};
pub use unsent::Sent;

use std::path::PathBuf;

use rusqlite::{Connection, OptionalExtension, Result, Row, params};

use super::Store;
use super::contacts::choose_name;
use super::mentions::{Mention, Mentioned, NamedText, name_mentions};
use super::reactions::{Reaction, reactions_in};
use crate::whatsapp::{find_mentions, read_card, read_quoted};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Failed,
    Sending,
    #[default]
    Sent,
    Delivered,
    Read,
}

impl Status {
    pub fn to_number(self) -> i64 {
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

// Text of a message its author took back.
pub const DELETED: &str = "This message was deleted";
// shown in its place when it was mine
pub const DELETED_BY_ME: &str = "You deleted this message";

// stands in for my own id as the sender of messages and reactions
pub const ME: &str = "me";

// What a message is made of.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Text,
    Photo,
    Sticker,
    // a vector animation the app has no renderer for
    LottieSticker,
    Video,
    // a short video without sound that repeats
    Gif,
    // a video recorded inside the chat, round on a phone
    VideoNote,
    // recorded inside the chat
    Voice,
    Audio,
    Document,
    // something this version cannot show, the whole message is stored for a later one
    Unsupported,
    // may be opened once and only on the phone, so nothing of it is stored
    ViewOnce,
    // it could not be decrypted yet
    Waiting,
    // a line about a call, its text is one of those of CallOutcome
    Call,
}

impl Kind {
    pub fn to_number(self) -> i64 {
        match self {
            Kind::Text => 0,
            Kind::Photo => 1,
            Kind::Sticker => 2,
            Kind::LottieSticker => 3,
            Kind::Video => 4,
            Kind::Gif => 5,
            Kind::Voice => 6,
            Kind::Audio => 7,
            Kind::Document => 8,
            Kind::Unsupported => 9,
            Kind::ViewOnce => 10,
            Kind::Waiting => 11,
            Kind::VideoNote => 12,
            Kind::Call => 13,
        }
    }

    pub fn from_number(number: i64) -> Self {
        match number {
            1 => Kind::Photo,
            2 => Kind::Sticker,
            3 => Kind::LottieSticker,
            4 => Kind::Video,
            5 => Kind::Gif,
            6 => Kind::Voice,
            7 => Kind::Audio,
            8 => Kind::Document,
            9 => Kind::Unsupported,
            10 => Kind::ViewOnce,
            11 => Kind::Waiting,
            12 => Kind::VideoNote,
            13 => Kind::Call,
            _ => Kind::Text,
        }
    }

    pub fn is_video(self) -> bool {
        matches!(self, Kind::Video | Kind::Gif | Kind::VideoNote)
    }

    // drawn as a picture that fills its bubble
    pub fn is_picture(self) -> bool {
        self == Kind::Photo || self.is_video()
    }

    // drawn as a line with what is known about the file
    pub fn is_file(self) -> bool {
        matches!(self, Kind::Voice | Kind::Audio | Kind::Document)
    }

    // someone sent a file that can be saved, a sticker is none of these
    pub fn has_file(self) -> bool {
        self.is_picture() || self.is_file()
    }
}

// A file that belongs to a message.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Media {
    // protobuf with the keys needed to download the file, None for one sent from here
    pub proto: Option<Vec<u8>>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub facts: FileFacts,
}

// The message another one answers.
#[derive(Debug, Clone, PartialEq)]
pub struct Quote {
    pub id: String,
    pub sender: String,
    pub text: String,
}

// a quote as the UI shows it
#[derive(Debug, Clone, PartialEq)]
pub struct ShownQuote {
    pub id: String,
    pub sender_name: String,
    // only known while the quoted message is here
    pub from_me: bool,
    pub text: String,
    pub kind: Kind,
    // of a video or a sound
    pub seconds: Option<u32>,
}

// A message on its way into the store.
#[derive(Debug, Clone, Default)]
pub struct NewMessage {
    pub chat: String,
    pub id: String,
    pub sender: String,
    pub from_me: bool,
    pub text: String,
    pub sent_at: i64,
    pub status: Status,
    pub kind: Kind,
    pub media: Option<Media>,
    // the whole message as protobuf
    pub proto: Option<Vec<u8>>,
    pub quote: Option<Quote>,
    pub is_starred: bool,
    pub is_edited: bool,
    pub is_played: bool,
    // unix seconds, only for disappearing messages
    pub expires_at: Option<i64>,
    // someone keeps it, so it does not disappear any more
    pub is_kept: bool,
}

// A message as the UI shows it.
#[derive(Debug, Clone)]
pub struct Message {
    // stays the same when the message gets its final id
    pub row: i64,
    pub chat: String,
    pub id: String,
    pub sender: String,
    pub sender_name: String,
    pub from_me: bool,
    // with names in place of the ids in mentions
    pub text: String,
    pub mentions: Vec<Mention>,
    pub sent_at: i64,
    pub status: Status,
    pub kind: Kind,
    // false when there are no keys, so the file can never be downloaded
    pub has_media: bool,
    pub media_path: Option<PathBuf>,
    pub media_size: Option<(u32, u32)>,
    pub facts: FileFacts,
    // of a text with a link
    pub card: Option<LinkCard>,
    // a voice message, by me when i got it and by the other side when i sent it
    pub is_played: bool,
    pub is_starred: bool,
    pub is_edited: bool,
    pub is_pinned: bool,
    // 0 when it was not, 1 for once, more the further it went
    pub forwarded: u32,
    // the message this one answers
    pub quote: Option<ShownQuote>,
    // most frequent first
    pub reactions: Vec<Reaction>,
}

impl Message {
    pub fn is_deleted(&self) -> bool {
        self.kind == Kind::Text && self.text == DELETED
    }

    // versions before this one did not keep what is needed to download it
    pub fn has_no_file(&self) -> bool {
        !self.has_media && self.media_path.is_none()
    }
}

// What a read receipt needs to point at a message.
#[derive(Debug, Clone)]
pub struct UnreadMessage {
    pub id: String,
    pub address: String,
    pub sender: String,
}

// Where the file of a message can come from.
#[derive(Debug)]
pub struct MediaSource {
    pub kind: Kind,
    pub proto: Option<Vec<u8>>,
    pub path: Option<PathBuf>,
    pub sent_at: i64,
}

// Ids are chosen by the sender, so a message only changes for the one who wrote it.
// Expects that person as ?3.
const SAME_AUTHOR: &str = "(from_me = 1 OR ?3 = COALESCE(
    (SELECT phone FROM id_links WHERE lid = messages.sender), messages.sender))";

// what the sender found behind a link
#[derive(Debug, Clone, PartialEq)]
pub struct LinkCard {
    pub title: String,
    pub description: String,
    pub picture: CardPicture,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CardPicture {
    None,
    // it came with the message
    Small,
    // it has to be downloaded
    Large,
}

// a photo or video, as the viewer lists them
pub struct Viewable {
    pub id: String,
    pub kind: Kind,
    // none for a photo, and for a video that came without it
    pub seconds: Option<u32>,
}

// ?4 is the time now, ?5 stands for me
const QUESTION: &str = "
SELECT m.id, COALESCE(l.phone, m.sender), p.full_name, p.push_name, m.from_me,
       m.text, m.sent_at, m.status, m.image IS NOT NULL, m.image_path,
       m.rowid, m.kind, m.media_width, m.media_height, m.starred, m.edited,
       m.pinned_until > ?4, m.quote_id, COALESCE(ql.phone, m.quote_sender),
       m.quote_text, q.full_name, q.push_name,
       COALESCE((SELECT from_me FROM messages
                 WHERE chat = m.chat AND id = m.quote_id), m.quote_sender = ?5, 0),
       m.file_name, m.file_size, m.seconds, m.pages, m.wave,
       m.played, CASE WHEN m.kind = 0 THEN m.image END,
       CASE WHEN instr(m.text, '@') OR (m.quote_id IS NOT NULL AND o.id IS NULL)
            THEN m.proto END,
       o.kind, o.seconds, m.chat, m.forwarded
FROM messages m
LEFT JOIN id_links l ON l.lid = m.sender
LEFT JOIN contacts p ON p.id = COALESCE(l.phone, m.sender)
LEFT JOIN id_links ql ON ql.lid = m.quote_sender
LEFT JOIN contacts q ON q.id = COALESCE(ql.phone, m.quote_sender)
LEFT JOIN messages o ON o.chat = m.chat AND o.id = m.quote_id
";

// the columns are those of the question above
fn read_message(connection: &Connection, row: &Row<'_>) -> Result<Message> {
    let sender: String = row.get(1)?;
    let media_path: Option<String> = row.get(9)?;
    let width: Option<u32> = row.get(12)?;
    let height: Option<u32> = row.get(13)?;
    let card: Option<Vec<u8>> = row.get(29)?;
    let text: String = row.get(5)?;
    let is_edited = row.get(15)?;
    let NamedText { text, mentions } = name_mentions(connection, &text, read_mentions(row, 30)?.as_ref(), is_edited)?;

    Ok(Message {
        row: row.get(10)?,
        chat: row.get(33)?,
        id: row.get(0)?,
        sender_name: choose_name(&sender, None, row.get(2)?, row.get(3)?),
        sender,
        from_me: row.get(4)?,
        text,
        mentions,
        sent_at: row.get(6)?,
        status: Status::from_number(row.get(7)?),
        kind: Kind::from_number(row.get(11)?),
        has_media: row.get(8)?,
        media_path: media_path.map(PathBuf::from),
        media_size: width.zip(height),
        facts: FileFacts {
            name: row.get(23)?,
            size: row.get(24)?,
            seconds: row.get(25)?,
            pages: row.get(26)?,
            wave: row.get(27)?,
        },
        card: card.and_then(|card| read_card(&card)),
        is_played: row.get(28)?,
        is_starred: row.get(14)?,
        is_edited,
        is_pinned: row.get(16)?,
        forwarded: row.get(34)?,
        quote: read_quote(connection, row)?,
        reactions: Vec::new(),
    })
}

// none when the message is not stored as a whole
pub fn read_mentions(row: &Row<'_>, column: usize) -> Result<Option<Mentioned>> {
    let proto: Option<Vec<u8>> = row.get(column)?;

    Ok(proto.and_then(|proto| find_mentions(&proto)))
}

fn read_quote(connection: &Connection, row: &Row<'_>) -> Result<Option<ShownQuote>> {
    let Some(id) = row.get(17)? else {
        return Ok(None);
    };

    let sender = row.get::<_, Option<String>>(18)?.unwrap_or_default();
    let text = row.get::<_, Option<String>>(19)?.unwrap_or_default();

    // the message itself knows best, but it can be gone or in another chat
    let (kind, seconds) = match row.get::<_, Option<i64>>(31)? {
        Some(kind) => (Kind::from_number(kind), row.get(32)?),
        None => {
            let answer: Option<Vec<u8>> = row.get(30)?;

            answer.and_then(|answer| read_quoted(&answer)).unwrap_or_default()
        }
    };

    Ok(Some(ShownQuote {
        id,
        kind,
        seconds,
        from_me: row.get(22)?,
        text: name_mentions(connection, &text, None, false)?.text,
        sender_name: choose_name(&sender, None, row.get(20)?, row.get(21)?),
    }))
}

impl Store {
    // The newest `limit` messages, oldest first. With a row they end there instead.
    pub fn messages(&self, chat: &str, limit: u32, until: Option<i64>) -> Result<Vec<Message>> {
        let connection = self.lock();

        let mut statement = connection.prepare_cached(&format!(
            "{QUESTION}
             WHERE m.chat = ?1 AND m.hidden = 0
               AND (m.sent_at, m.rowid) <= (
                   COALESCE((SELECT sent_at FROM messages WHERE rowid = ?3), 9223372036854775807),
                   COALESCE(?3, 9223372036854775807))
             ORDER BY m.sent_at DESC, m.rowid DESC
             LIMIT ?2"
        ))?;

        let now = chrono::Utc::now().timestamp();

        let rows = statement.query_map(params![chat, limit, until, now, ME], |row| read_message(&connection, row))?;

        let mut messages: Vec<Message> = rows.collect::<Result<_>>()?;
        messages.reverse();

        let mut reactions = reactions_in(&connection, chat)?;

        for message in &mut messages {
            message.reactions = reactions.remove(&message.id).unwrap_or_default();
        }

        Ok(messages)
    }

    pub fn message_row(&self, chat: &str, id: &str) -> Result<Option<i64>> {
        self.lock()
            .query_row(
                "SELECT rowid FROM messages WHERE chat = ?1 AND id = ?2 AND hidden = 0",
                [chat, id],
                |row| row.get(0),
            )
            .optional()
    }

    pub fn message(&self, chat: &str, id: &str) -> Result<Option<Message>> {
        let Some(row) = self.message_row(chat, id)? else {
            return Ok(None);
        };

        Ok(self.messages(chat, 1, Some(row))?.pop())
    }

    // photos and videos, the oldest first, only those that can be shown
    pub fn viewables(&self, chat: &str) -> Result<Vec<Viewable>> {
        let connection = self.lock();

        let mut statement = connection.prepare_cached(
            "SELECT id, kind, seconds FROM messages
             WHERE chat = ?1 AND hidden = 0 AND kind IN (?2, ?3, ?4, ?5)
               AND (image IS NOT NULL OR image_path IS NOT NULL)
             ORDER BY sent_at, rowid",
        )?;

        let kinds = [Kind::Photo, Kind::Video, Kind::Gif, Kind::VideoNote].map(Kind::to_number);
        let viewables = statement.query_map(
            params![chat, kinds[0], kinds[1], kinds[2], kinds[3]],
            |row| {
                Ok(Viewable {
                    id: row.get(0)?,
                    kind: Kind::from_number(row.get(1)?),
                    seconds: row.get(2)?,
                })
            },
        )?;

        viewables.collect()
    }

    // what comes right after a voice message, none unless it is another one
    pub fn next_voice(&self, chat: &str, id: &str) -> Result<Option<Message>> {
        let Some(row) = self.message_row(chat, id)? else {
            return Ok(None);
        };

        let next: Option<String> = self
            .lock()
            .query_row(
                "SELECT id FROM messages
                 WHERE chat = ?1 AND hidden = 0 AND (sent_at, rowid) > (
                     (SELECT sent_at FROM messages WHERE rowid = ?2), ?2)
                 ORDER BY sent_at, rowid LIMIT 1",
                params![chat, row],
                |row| row.get(0),
            )
            .optional()?;

        let Some(next) = next else {
            return Ok(None);
        };

        Ok(self
            .message(chat, &next)?
            .filter(|message| message.kind == Kind::Voice))
    }

    // The row that many messages later, None when the newest message is not further away.
    pub fn later_row(&self, chat: &str, row: i64, count: u32) -> Result<Option<i64>> {
        let connection = self.lock();

        let mut statement = connection.prepare_cached(
            "SELECT rowid FROM messages
             WHERE chat = ?1 AND hidden = 0 AND (sent_at, rowid) > (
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

    // whole messages, the newest first. leaves out what was sent from this app
    pub fn newest_protos(&self, chat: &str) -> Result<Vec<Vec<u8>>> {
        const LOOKED_AT: u32 = 20;

        let connection = self.lock();

        let mut statement = connection.prepare_cached(
            "SELECT proto FROM messages
             WHERE chat = ?1 AND proto IS NOT NULL AND sender <> ?2
             ORDER BY sent_at DESC, rowid DESC
             LIMIT ?3",
        )?;

        let protos = statement.query_map(params![chat, ME, LOOKED_AT], |row| row.get(0))?;

        protos.collect()
    }

    // The newest incoming messages, as many as the chat counts as unread.
    pub fn unread_messages(&self, chat: &str) -> Result<Vec<UnreadMessage>> {
        let connection = self.lock();

        let mut statement = connection.prepare_cached(
            "SELECT id, address, sender FROM messages
             WHERE chat = ?1 AND from_me = 0 AND kind <> 13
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
}
