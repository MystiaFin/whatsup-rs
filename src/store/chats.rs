use rusqlite::{OptionalExtension, Result, params};

use super::Store;
use super::contacts::{choose_name, resolve_id};
use super::messages::Kind;

#[derive(Debug, Clone)]
pub struct Chat {
    pub id: String,
    pub name: String,
    pub unread: u32,
    pub last_text: String,
    pub last_kind: Kind,
    pub last_from_me: bool,
    pub last_at: i64,
}

impl Chat {
    pub fn is_group(&self) -> bool {
        self.id.ends_with("@g.us")
    }
}

impl Store {
    /// Every chat that has a message, newest first.
    pub fn chats(&self) -> Result<Vec<Chat>> {
        let connection = self.lock();

        // sqlite fills text, from_me and kind from the same row that MAX picked
        let mut statement = connection.prepare_cached(
            "SELECT m.chat, c.name, p.full_name, p.push_name, COALESCE(c.unread, 0),
                    m.text, m.from_me, MAX(m.sent_at), m.kind
             FROM messages m
             LEFT JOIN chats c ON c.id = m.chat
             LEFT JOIN contacts p ON p.id = m.chat
             GROUP BY m.chat
             ORDER BY MAX(m.sent_at) DESC",
        )?;

        let rows = statement.query_map([], |row| {
            let id: String = row.get(0)?;
            let name = choose_name(&id, row.get(1)?, row.get(2)?, row.get(3)?);

            Ok(Chat {
                id,
                name,
                unread: row.get(4)?,
                last_text: row.get(5)?,
                last_from_me: row.get(6)?,
                last_at: row.get(7)?,
                last_kind: Kind::from_number(row.get(8)?),
            })
        })?;

        rows.collect()
    }

    pub fn set_chat_name(&self, id: &str, name: &str) -> Result<()> {
        let connection = self.lock();
        let id = resolve_id(&connection, id)?;

        connection.execute(
            "INSERT INTO chats (id, name) VALUES (?1, ?2)
             ON CONFLICT (id) DO UPDATE SET name = ?2",
            params![id, name],
        )?;

        Ok(())
    }

    pub fn set_unread(&self, id: &str, unread: u32) -> Result<()> {
        let connection = self.lock();
        let id = resolve_id(&connection, id)?;

        connection.execute(
            "INSERT INTO chats (id, unread) VALUES (?1, ?2)
             ON CONFLICT (id) DO UPDATE SET unread = ?2",
            params![id, unread],
        )?;

        Ok(())
    }

    pub fn add_unread(&self, id: &str) -> Result<()> {
        let connection = self.lock();
        let id = resolve_id(&connection, id)?;

        connection.execute(
            "INSERT INTO chats (id, unread) VALUES (?1, 1)
             ON CONFLICT (id) DO UPDATE SET unread = unread + 1",
            [id],
        )?;

        Ok(())
    }

    /// Unix seconds. 0 means not muted, i64::MAX means forever.
    pub fn set_muted_until(&self, id: &str, muted_until: i64) -> Result<()> {
        let connection = self.lock();
        let id = resolve_id(&connection, id)?;

        connection.execute(
            "INSERT INTO chats (id, muted_until) VALUES (?1, ?2)
             ON CONFLICT (id) DO UPDATE SET muted_until = ?2",
            params![id, muted_until],
        )?;

        Ok(())
    }

    pub fn is_muted(&self, id: &str, now: i64) -> Result<bool> {
        let connection = self.lock();
        let id = resolve_id(&connection, id)?;

        let muted_until: Option<i64> = connection
            .query_row("SELECT muted_until FROM chats WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()?;

        Ok(muted_until.unwrap_or(0) > now)
    }

    pub fn chat_name(&self, id: &str) -> Result<String> {
        let chat_name: Option<String> = {
            let connection = self.lock();
            let id = resolve_id(&connection, id)?;

            connection
                .query_row("SELECT name FROM chats WHERE id = ?1", [id], |row| {
                    row.get(0)
                })
                .optional()?
                .flatten()
        };

        // a group has no contact entry, a person's saved name wins over the chat name
        if id.ends_with("@g.us") {
            return Ok(chat_name.unwrap_or_else(|| "Unnamed group".to_string()));
        }

        self.display_name(id)
    }
}
