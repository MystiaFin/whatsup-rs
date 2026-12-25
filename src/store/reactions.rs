use std::collections::HashMap;

use rusqlite::{Connection, Result, params};

use super::Store;
use super::contacts::resolve_id;

/// How often an emoji was given to one message.
#[derive(Debug, Clone, PartialEq)]
pub struct Reaction {
    pub emoji: String,
    pub count: u32,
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
}

/// By message id.
pub fn reactions_in(
    connection: &Connection,
    chat: &str,
) -> Result<HashMap<String, Vec<Reaction>>> {
    let mut statement = connection.prepare_cached(
        "SELECT message, emoji, COUNT(*) FROM reactions
         WHERE chat = ?1
         GROUP BY message, emoji
         ORDER BY COUNT(*) DESC, MIN(rowid)",
    )?;
    let mut rows = statement.query([chat])?;
    let mut reactions: HashMap<String, Vec<Reaction>> = HashMap::new();

    while let Some(row) = rows.next()? {
        let reaction = Reaction {
            emoji: row.get(1)?,
            count: row.get(2)?,
        };

        reactions.entry(row.get(0)?).or_default().push(reaction);
    }

    Ok(reactions)
}
