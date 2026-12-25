use rusqlite::{Result, params};

use super::Store;
use super::contacts::resolve_id;

/// What someone did with my message, and when, in unix seconds.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Seen {
    pub delivered_at: Option<i64>,
    pub read_at: Option<i64>,
    pub played_at: Option<i64>,
}

impl Store {
    /// Only for my own messages. The first time counts.
    pub fn add_receipt(&self, chat: &str, message: &str, sender: &str, seen: Seen) -> Result<()> {
        let connection = self.lock();
        let chat = resolve_id(&connection, chat)?;
        let sender = resolve_id(&connection, sender)?;

        connection.execute(
            "INSERT INTO receipts (chat, message, sender, delivered_at, read_at, played_at)
             SELECT ?1, ?2, ?3, ?4, ?5, ?6 WHERE EXISTS (
                 SELECT 1 FROM messages WHERE chat = ?1 AND id = ?2 AND from_me = 1)
             ON CONFLICT (chat, message, sender) DO UPDATE SET
                 delivered_at = COALESCE(delivered_at, excluded.delivered_at),
                 read_at = COALESCE(read_at, excluded.read_at),
                 played_at = COALESCE(played_at, excluded.played_at)",
            params![
                chat,
                message,
                sender,
                seen.delivered_at,
                seen.read_at,
                seen.played_at
            ],
        )?;

        Ok(())
    }
}
