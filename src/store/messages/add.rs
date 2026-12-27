use rusqlite::{Connection, OptionalExtension, Result, params};

use super::super::Store;
use super::super::calls::has_other_line;
use super::super::contacts::resolve_id;
use super::super::receipts::apply_early_receipts;
use super::super::removal::{forget_file_facts, forget_view_once, mark_deleted, remove_file};
use super::{DELETED, Kind, NewMessage, SAME_AUTHOR};
use crate::whatsapp::read_forwarded;

impl Store {
    // Returns false when the message was already stored.
    pub fn add_message(&self, message: &NewMessage) -> Result<bool> {
        let connection = self.lock();
        let chat = resolve_id(&connection, &message.chat)?;
        let sender = resolve_id(&connection, &message.sender)?;

        if message.kind != Kind::Waiting {
            // here is what the placeholder was waiting for
            connection.execute(
                &format!(
                    "DELETE FROM messages
                     WHERE chat = ?1 AND id = ?2 AND from_me = ?4 AND kind = ?5 AND {SAME_AUTHOR}"
                ),
                params![chat, message.id, sender, message.from_me, Kind::Waiting.to_number()],
            )?;
        }

        // it was written down here already
        if message.kind == Kind::Call && has_other_line(&connection, &chat, &message.id, message.sent_at)? {
            return Ok(false);
        }

        let media = message.media.as_ref();
        let quote = message.quote.as_ref();
        let facts = media.map(|media| &media.facts);

        // the image columns are older than the other kinds, they hold the file of any kind
        let added = connection.execute(
            "INSERT OR IGNORE INTO messages
                 (chat, id, address, sender, from_me, text, sent_at, status,
                  image, kind, media_width, media_height, proto, starred, edited, expires_at,
                  quote_id, quote_sender, quote_text, file_name, file_size, seconds, pages,
                  wave, played, forwarded)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                     ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26)",
            params![
                chat,
                message.id,
                message.chat,
                message.sender,
                message.from_me,
                message.text,
                message.sent_at,
                message.status.to_number(),
                media.and_then(|media| media.proto.as_ref()),
                message.kind.to_number(),
                media.and_then(|media| media.width),
                media.and_then(|media| media.height),
                message.proto,
                message.is_starred,
                message.is_edited,
                message.expires_at,
                quote.map(|quote| &quote.id),
                quote.map(|quote| &quote.sender),
                quote.map(|quote| &quote.text),
                facts.and_then(|facts| facts.name.as_ref()),
                facts.and_then(|facts| facts.size),
                facts.and_then(|facts| facts.seconds),
                facts.and_then(|facts| facts.pages),
                facts.and_then(|facts| facts.wave.as_ref()),
                message.is_played,
                message.proto.as_deref().map_or(0, read_forwarded),
            ],
        )?;

        if added == 0 {
            complete(&connection, &chat, &sender, message)?;
        } else if message.from_me {
            apply_early_receipts(&connection, &chat, &message.id)?;
        }

        Ok(added > 0)
    }
}

// The same message came again, from the history. It fills what an earlier version threw away.
fn complete(connection: &Connection, chat: &str, sender: &str, message: &NewMessage) -> Result<()> {
    let stored: Option<(i64, i64, String)> = connection
        .query_row(
            &format!(
                "SELECT rowid, kind, text FROM messages
                 WHERE chat = ?1 AND id = ?2 AND from_me = ?4 AND {SAME_AUTHOR}"
            ),
            params![chat, message.id, sender, message.from_me],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;

    let Some((row, kind, text)) = stored else {
        return Ok(());
    };

    let kind = Kind::from_number(kind);
    let is_deleted = kind == Kind::Text && text == DELETED;

    if is_deleted || kind == Kind::ViewOnce || message.kind == Kind::Waiting {
        return Ok(());
    }

    if message.kind == Kind::ViewOnce {
        forget_file_facts(connection, row)?;

        return forget_view_once(connection, row);
    }

    // its author took it back while this device was not linked
    if message.kind == Kind::Text && message.text == DELETED {
        if let Some(path) = mark_deleted(connection, row)? {
            remove_file(path);
        }

        return Ok(());
    }

    if message.is_edited {
        connection.execute(
            "UPDATE messages SET text = ?2 WHERE rowid = ?1",
            params![row, message.text],
        )?;
    }

    complete_file(connection, row, kind, message)?;
    fill_gaps(connection, row, kind, message)
}

fn is_sticker(kind: Kind) -> bool {
    matches!(kind, Kind::Sticker | Kind::LottieSticker)
}

// earlier versions only wrote what kind of file it was
fn complete_file(connection: &Connection, row: i64, stored_kind: Kind, message: &NewMessage) -> Result<()> {
    if was_label(stored_kind, message.kind) {
        return set_file(connection, row, message);
    }

    let Some(media) = &message.media else {
        return Ok(());
    };

    if is_sticker(stored_kind) && is_sticker(message.kind) && media.proto.is_some() {
        connection.execute(
            "UPDATE messages
             SET kind = ?2, media_width = ?3, media_height = ?4, text = ?5
             WHERE rowid = ?1 AND image IS NULL",
            params![row, message.kind.to_number(), media.width, media.height, message.text],
        )?;
    }

    Ok(())
}

// "[video]" in place of the video. photos were always stored as photos
fn was_label(stored_kind: Kind, kind: Kind) -> bool {
    let is_label = matches!(stored_kind, Kind::Text | Kind::Unsupported);

    is_label && kind.has_file() && kind != Kind::Photo
}

// what is stored already stays
fn fill_gaps(connection: &Connection, row: i64, stored_kind: Kind, message: &NewMessage) -> Result<()> {
    let is_same_file = stored_kind == message.kind
        || was_label(stored_kind, message.kind)
        || is_sticker(stored_kind) && is_sticker(message.kind);

    // otherwise they belong to a file of another kind
    let keys = message
        .media
        .as_ref()
        .filter(|_| is_same_file)
        .and_then(|media| media.proto.as_ref());

    let quote = message.quote.as_ref();

    connection.execute(
        "UPDATE messages
         SET proto = COALESCE(proto, ?2), image = COALESCE(image, ?3),
             starred = MAX(starred, ?4), edited = MAX(edited, ?5),
             played = MAX(played, ?12),
             expires_at = CASE WHEN ?11 THEN NULL ELSE COALESCE(expires_at, ?6) END,
             quote_id = COALESCE(quote_id, ?7),
             quote_sender = COALESCE(quote_sender, ?8), quote_text = COALESCE(quote_text, ?9),
             status = CASE WHEN from_me = 1 THEN MAX(status, ?10) ELSE status END
         WHERE rowid = ?1",
        params![
            row,
            message.proto,
            keys,
            message.is_starred,
            message.is_edited,
            message.expires_at,
            quote.map(|quote| &quote.id),
            quote.map(|quote| &quote.sender),
            quote.map(|quote| &quote.text),
            message.status.to_number(),
            message.is_kept,
            message.is_played,
        ],
    )?;

    Ok(())
}

// a label becomes the file it stood for. an edited text is the newest caption
pub fn set_file(connection: &Connection, row: i64, message: &NewMessage) -> Result<()> {
    let Some(media) = &message.media else {
        return Ok(());
    };

    connection.execute(
        "UPDATE messages
         SET kind = ?2, text = CASE WHEN edited = 1 THEN text ELSE ?3 END,
             image = COALESCE(image, ?4), media_width = ?5, media_height = ?6,
             file_name = ?7, file_size = ?8, seconds = ?9, pages = ?10, wave = ?11
         WHERE rowid = ?1",
        params![
            row,
            message.kind.to_number(),
            message.text,
            media.proto,
            media.width,
            media.height,
            media.facts.name,
            media.facts.size,
            media.facts.seconds,
            media.facts.pages,
            media.facts.wave,
        ],
    )?;

    Ok(())
}
