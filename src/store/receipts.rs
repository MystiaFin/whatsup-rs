use rusqlite::{Result, params};

use super::Store;
use super::contacts::{choose_name, resolve_id};

/// What someone did with my message, and when, in unix seconds.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Seen {
    pub delivered_at: Option<i64>,
    pub read_at: Option<i64>,
    pub played_at: Option<i64>,
}

// one person who got my message
#[derive(Debug, Clone, PartialEq)]
pub struct Receiver {
    pub id: String,
    pub name: String,
    pub seen: Seen,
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

    // the last one who read it first
    pub fn receivers(&self, chat: &str, message: &str) -> Result<Vec<Receiver>> {
        let connection = self.lock();

        let mut statement = connection.prepare_cached(
            "SELECT r.sender, p.full_name, p.push_name, r.delivered_at, r.read_at, r.played_at
             FROM receipts r LEFT JOIN contacts p ON p.id = r.sender
             WHERE r.chat = ?1 AND r.message = ?2
             ORDER BY r.read_at DESC, r.delivered_at DESC",
        )?;

        let receivers = statement.query_map([chat, message], |row| {
            let id: String = row.get(0)?;

            Ok(Receiver {
                name: choose_name(&id, None, row.get(1)?, row.get(2)?),
                id,
                seen: Seen {
                    delivered_at: row.get(3)?,
                    read_at: row.get(4)?,
                    played_at: row.get(5)?,
                },
            })
        })?;

        receivers.collect()
    }
}
