use rusqlite::{OptionalExtension, Result, params};

use super::Store;
use super::messages::{DELETED, Kind, Status};

// the message the phone counts back from when it is asked for older ones
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryAnchor {
    pub row: i64,
    pub address: String,
    pub id: String,
    pub from_me: bool,
    // unix seconds
    pub sent_at: i64,
}

impl Store {
    // earlier versions kept only a part of each message. finds the newest one like that between
    // two times, unless the phone was already asked for it. none when nothing is missing
    pub fn find_history_gap(
        &self,
        chat: &str,
        oldest_sent_at: i64,
        newest_sent_at: i64,
    ) -> Result<Option<HistoryAnchor>> {
        let connection = self.lock();

        let incomplete: Option<(i64, i64)> = connection
            .prepare_cached(
                "SELECT rowid, sent_at FROM messages
                 WHERE chat = ?1 AND sent_at BETWEEN ?2 AND ?3
                   AND proto IS NULL AND asked = 0 AND kind <= ?4 AND text <> ?5 AND status >= ?6
                 ORDER BY sent_at DESC, rowid DESC
                 LIMIT 1",
            )?
            .query_row(
                params![
                    chat,
                    oldest_sent_at,
                    newest_sent_at,
                    Kind::LottieSticker.to_number(),
                    DELETED,
                    Status::Sent.to_number(),
                ],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;

        let Some((incomplete_row, incomplete_sent_at)) = incomplete else {
            return Ok(None);
        };

        // the phone leaves out the message it counts from, so that is the next newer one.
        // the newest message of a chat has none after it and can only count from itself
        connection
            .prepare_cached(
                "SELECT rowid, address, id, from_me, sent_at FROM messages
                 WHERE chat = ?1 AND (sent_at, rowid) >= (?2, ?3) AND status >= ?4
                 ORDER BY rowid = ?3, sent_at, rowid
                 LIMIT 1",
            )?
            .query_row(
                params![
                    chat,
                    incomplete_sent_at,
                    incomplete_row,
                    Status::Sent.to_number()
                ],
                |row| {
                    Ok(HistoryAnchor {
                        row: row.get(0)?,
                        address: row.get(1)?,
                        id: row.get(2)?,
                        from_me: row.get(3)?,
                        sent_at: row.get(4)?,
                    })
                },
            )
            .optional()
    }

    // the phone answered, what is still missing now it does not have either
    pub fn mark_history_asked(
        &self,
        chat: &str,
        anchor: &HistoryAnchor,
        message_count: u32,
    ) -> Result<()> {
        self.lock().execute(
            "UPDATE messages SET asked = 1 WHERE rowid IN (
                 SELECT rowid FROM messages
                 WHERE chat = ?1 AND (sent_at, rowid) <= (?2, ?3)
                 ORDER BY sent_at DESC, rowid DESC
                 LIMIT ?4)",
            // one more for the message it counts from
            params![chat, anchor.sent_at, anchor.row, message_count + 1],
        )?;

        Ok(())
    }
}
