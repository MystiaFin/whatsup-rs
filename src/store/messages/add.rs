use rusqlite::{Result, params};

use super::super::Store;
use super::super::contacts::resolve_id;
use super::{Kind, NewMessage};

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
}
