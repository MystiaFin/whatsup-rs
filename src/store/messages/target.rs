use rusqlite::{OptionalExtension, Result};

use super::super::Store;
use super::super::contacts::resolve_id;
use super::super::mentions::name_mentions;
use super::{Kind, Media, Status, read_mentions};

// what it takes to point whatsapp at a message
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub id: String,
    // the id the chat had when the message came, a private one or a phone number
    pub address: String,
    // ME for one that was sent from here
    pub sender: String,
    pub from_me: bool,
    pub sent_at: i64,
}

// everything that is needed to send a message once more
#[derive(Debug, Clone, PartialEq)]
pub struct Original {
    pub target: Target,
    pub text: String,
    pub kind: Kind,
    pub status: Status,
    pub is_edited: bool,
    // none for a message from an earlier version
    pub proto: Option<Vec<u8>>,
    pub media: Option<Media>,
    pub media_path: Option<String>,
}

impl Store {
    pub fn original(&self, chat: &str, id: &str) -> Result<Option<Original>> {
        self.lock()
            .query_row(
                "SELECT address, sender, from_me, sent_at,
                        COALESCE(NULLIF(text, ''), file_name, ''), kind, status, edited, proto,
                        image, media_width, media_height, image_path
                 FROM messages WHERE chat = ?1 AND id = ?2",
                [chat, id],
                |row| {
                    let kind = Kind::from_number(row.get(5)?);

                    let media = Media {
                        proto: row.get(9)?,
                        width: row.get(10)?,
                        height: row.get(11)?,
                        ..Media::default()
                    };

                    Ok(Original {
                        target: Target {
                            id: id.to_string(),
                            address: row.get(0)?,
                            sender: row.get(1)?,
                            from_me: row.get(2)?,
                            sent_at: row.get(3)?,
                        },
                        text: row.get(4)?,
                        kind,
                        status: Status::from_number(row.get(6)?),
                        is_edited: row.get(7)?,
                        proto: row.get(8)?,
                        media: (kind != Kind::Text).then_some(media),
                        media_path: row.get(12)?,
                    })
                },
            )
            .optional()
    }
}

impl Store {
    // the newest message that whatsapp knows, none in an empty chat
    pub fn newest_known(&self, chat: &str) -> Result<Option<Target>> {
        let connection = self.lock();
        let chat = resolve_id(&connection, chat)?;

        connection
            .query_row(
                "SELECT id, address, sender, from_me, sent_at FROM messages
                 WHERE chat = ?1 AND status >= ?2 AND kind <> 13
                 ORDER BY sent_at DESC, rowid DESC LIMIT 1",
                rusqlite::params![chat, Status::Sent.to_number()],
                |row| {
                    Ok(Target {
                        id: row.get(0)?,
                        address: row.get(1)?,
                        sender: row.get(2)?,
                        from_me: row.get(3)?,
                        sent_at: row.get(4)?,
                    })
                },
            )
            .optional()
    }

    // unix seconds, 0 for an empty chat. also counts what was not sent yet
    pub fn newest_at(&self, chat: &str) -> Result<i64> {
        let connection = self.lock();
        let chat = resolve_id(&connection, chat)?;

        connection.query_row(
            "SELECT COALESCE(MAX(sent_at), 0) FROM messages WHERE chat = ?1",
            [chat],
            |row| row.get(0),
        )
    }
}

// a message that stands above the chat for a while
#[derive(Debug, Clone, PartialEq)]
pub struct PinnedMessage {
    pub id: String,
    pub text: String,
    pub kind: Kind,
}

impl Store {
    // the one that stays longest first
    pub fn pinned_messages(&self, chat: &str) -> Result<Vec<PinnedMessage>> {
        let connection = self.lock();
        let now = chrono::Utc::now().timestamp();

        let mut statement = connection.prepare_cached(
            "SELECT id, COALESCE(NULLIF(text, ''), file_name, ''), kind,
                    CASE WHEN instr(text, '@') THEN proto END, edited FROM messages
             WHERE chat = ?1 AND hidden = 0 AND pinned_until > ?2
             ORDER BY pinned_until DESC, rowid DESC",
        )?;

        let pinned = statement.query_map(rusqlite::params![chat, now], |row| {
            let text: String = row.get(1)?;
            let mentioned = read_mentions(row, 3)?;

            Ok(PinnedMessage {
                id: row.get(0)?,
                text: name_mentions(&connection, &text, mentioned.as_ref(), row.get(4)?)?.text,
                kind: Kind::from_number(row.get(2)?),
            })
        })?;

        pinned.collect()
    }
}
