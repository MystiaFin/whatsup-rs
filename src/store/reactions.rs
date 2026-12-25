use std::collections::HashMap;

use rusqlite::{Connection, Result, params};

use super::contacts::{choose_name, resolve_id};
use super::{ME, Store};

/// How often an emoji was given to one message.
#[derive(Debug, Clone, PartialEq)]
pub struct Reaction {
    pub emoji: String,
    pub count: u32,
    // one of them is mine
    pub is_mine: bool,
}

// one person and what they gave
#[derive(Debug, Clone, PartialEq)]
pub struct Reactor {
    // ME for my own
    pub id: String,
    pub name: String,
    pub emoji: String,
}

impl Store {
    /// One person has one reaction per message, no emoji takes it back.
    pub fn set_reaction(&self, chat: &str, message: &str, sender: &str, emoji: &str) -> Result<()> {
        let connection = self.lock();
        let chat = resolve_id(&connection, chat)?;
        let sender = resolve_id(&connection, sender)?;

        if emoji.is_empty() {
            connection.execute(
                "DELETE FROM reactions WHERE chat = ?1 AND message = ?2 AND sender = ?3",
                params![chat, message, sender],
            )?;

            return Ok(());
        }

        connection.execute(
            "INSERT OR REPLACE INTO reactions (chat, message, sender, emoji)
             VALUES (?1, ?2, ?3, ?4)",
            params![chat, message, sender, emoji],
        )?;

        Ok(())
    }

    // mine first, then in the order they came
    pub fn reactors(&self, chat: &str, message: &str) -> Result<Vec<Reactor>> {
        let connection = self.lock();

        let mut statement = connection.prepare_cached(
            "SELECT r.sender, p.full_name, p.push_name, r.emoji
             FROM reactions r LEFT JOIN contacts p ON p.id = r.sender
             WHERE r.chat = ?1 AND r.message = ?2
             ORDER BY r.sender <> ?3, r.rowid",
        )?;

        let reactors = statement.query_map([chat, message, ME], |row| {
            let id: String = row.get(0)?;

            Ok(Reactor {
                name: choose_name(&id, None, row.get(1)?, row.get(2)?),
                emoji: row.get(3)?,
                id,
            })
        })?;

        reactors.collect()
    }
}

/// By message id.
pub fn reactions_in(
    connection: &Connection,
    chat: &str,
) -> Result<HashMap<String, Vec<Reaction>>> {
    let mut statement = connection.prepare_cached(
        "SELECT message, emoji, COUNT(*), MAX(sender = ?2) FROM reactions
         WHERE chat = ?1
         GROUP BY message, emoji
         ORDER BY COUNT(*) DESC, MIN(rowid)",
    )?;
    let mut rows = statement.query([chat, ME])?;
    let mut reactions: HashMap<String, Vec<Reaction>> = HashMap::new();

    while let Some(row) = rows.next()? {
        let reaction = Reaction {
            emoji: row.get(1)?,
            count: row.get(2)?,
            is_mine: row.get(3)?,
        };

        reactions.entry(row.get(0)?).or_default().push(reaction);
    }

    Ok(reactions)
}
