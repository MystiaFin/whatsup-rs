use rusqlite::{Result, params};

use super::{Status, Store};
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

    // a group is only as far as its slowest member. returns whether the ticks changed
    pub fn raise_group_status(&self, chat: &str, message: &str) -> Result<bool> {
        let connection = self.lock();
        let chat = resolve_id(&connection, chat)?;

        let (member_count, reader_count, receiver_count): (u32, u32, u32) = connection.query_row(
            "SELECT COALESCE((SELECT other_members FROM chats WHERE id = ?1), 0),
                    COUNT(COALESCE(read_at, played_at)), COUNT(*)
             FROM receipts WHERE chat = ?1 AND message = ?2",
            params![chat, message],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;

        if member_count == 0 || receiver_count < member_count {
            return Ok(false);
        }

        let status = if reader_count >= member_count {
            Status::Read
        } else {
            Status::Delivered
        };

        let raised = connection.execute(
            "UPDATE messages SET status = ?3
             WHERE chat = ?1 AND id = ?2 AND from_me = 1 AND status < ?3",
            params![chat, message, status.to_number()],
        )?;

        Ok(raised > 0)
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
