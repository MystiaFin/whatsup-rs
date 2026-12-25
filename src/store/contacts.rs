use rusqlite::{Connection, OptionalExtension, Result, params};

use super::Store;
use super::messages::DELETED;

impl Store {
    pub fn set_full_name(&self, id: &str, name: &str) -> Result<()> {
        let connection = self.lock();
        let id = resolve_id(&connection, id)?;

        connection.execute(
            "INSERT INTO contacts (id, full_name) VALUES (?1, ?2)
             ON CONFLICT (id) DO UPDATE SET full_name = ?2",
            params![id, name],
        )?;

        Ok(())
    }

    /// The name people pick for themselves, used when they are not in the address book.
    pub fn set_push_name(&self, id: &str, name: &str) -> Result<()> {
        if name.is_empty() {
            return Ok(());
        }

        let connection = self.lock();
        let id = resolve_id(&connection, id)?;

        connection.execute(
            "INSERT INTO contacts (id, push_name) VALUES (?1, ?2)
             ON CONFLICT (id) DO UPDATE SET push_name = ?2",
            params![id, name],
        )?;

        Ok(())
    }

    /// Records that both ids are the same person and joins what was stored apart.
    pub fn link_ids(&self, lid: &str, phone: &str) -> Result<()> {
        let mut connection = self.lock();

        if resolve_id(&connection, lid)? == phone {
            return Ok(());
        }

        let transaction = connection.transaction()?;

        transaction.execute(
            "INSERT OR REPLACE INTO id_links (lid, phone) VALUES (?1, ?2)",
            params![lid, phone],
        )?;

        // a message can be under both ids, each with something the other one lacks
        transaction.execute(
            "UPDATE messages AS kept
             SET proto = COALESCE(kept.proto, twin.proto), image = COALESCE(kept.image, twin.image),
                 kind = CASE WHEN kept.image IS NULL THEN twin.kind ELSE kept.kind END,
                 starred = MAX(kept.starred, twin.starred), status = MAX(kept.status, twin.status)
             FROM messages AS twin
             WHERE kept.chat = ?2 AND twin.chat = ?1 AND twin.id = kept.id
               AND twin.from_me = kept.from_me AND kept.text <> ?3
               AND (kept.kind = twin.kind OR (kept.kind IN (2, 3) AND twin.kind IN (2, 3)))",
            params![lid, phone, DELETED],
        )?;

        transaction.execute(
            "UPDATE OR IGNORE messages SET chat = ?2 WHERE chat = ?1",
            params![lid, phone],
        )?;
        transaction.execute("DELETE FROM messages WHERE chat = ?1", [lid])?;

        transaction.execute(
            "UPDATE OR REPLACE system_messages SET chat = ?2 WHERE chat = ?1",
            params![lid, phone],
        )?;

        transaction.execute(
            "INSERT INTO chats (id, name, unread, muted_until, pinned, archived, marked_unread,
                                mentions, timer, timer_set_at, emptied_at)
             SELECT ?2, name, unread, muted_until, pinned, archived, marked_unread,
                    mentions, timer, timer_set_at, emptied_at FROM chats WHERE id = ?1
             ON CONFLICT (id) DO UPDATE SET
                 name = COALESCE(name, excluded.name),
                 unread = unread + excluded.unread,
                 muted_until = MAX(muted_until, excluded.muted_until),
                 pinned = MAX(pinned, excluded.pinned),
                 archived = MAX(archived, excluded.archived),
                 marked_unread = MAX(marked_unread, excluded.marked_unread),
                 mentions = mentions + excluded.mentions,
                 timer = CASE WHEN excluded.timer_set_at > timer_set_at
                     THEN excluded.timer ELSE timer END,
                 timer_set_at = MAX(timer_set_at, excluded.timer_set_at),
                 emptied_at = MAX(emptied_at, excluded.emptied_at)",
            params![lid, phone],
        )?;
        transaction.execute("DELETE FROM chats WHERE id = ?1", [lid])?;

        transaction.execute(
            "INSERT INTO contacts (id, full_name, push_name)
             SELECT ?2, full_name, push_name FROM contacts WHERE id = ?1
             ON CONFLICT (id) DO UPDATE SET
                 full_name = COALESCE(full_name, excluded.full_name),
                 push_name = COALESCE(push_name, excluded.push_name)",
            params![lid, phone],
        )?;
        transaction.execute("DELETE FROM contacts WHERE id = ?1", [lid])?;

        for table in ["reactions", "receipts"] {
            for column in ["chat", "sender"] {
                transaction.execute(
                    &format!("UPDATE OR IGNORE {table} SET {column} = ?2 WHERE {column} = ?1"),
                    params![lid, phone],
                )?;
            }

            transaction.execute(
                &format!("DELETE FROM {table} WHERE chat = ?1 OR sender = ?1"),
                [lid],
            )?;
        }

        // the picture is looked up again under the phone id
        transaction.execute("DELETE FROM avatars WHERE id = ?1", [lid])?;

        transaction.commit()
    }

    /// Phone id when it is known, otherwise the id itself.
    pub fn resolve(&self, id: &str) -> Result<String> {
        resolve_id(&self.lock(), id)
    }

    pub fn display_name(&self, id: &str) -> Result<String> {
        let connection = self.lock();
        let id = resolve_id(&connection, id)?;

        let names: Option<(Option<String>, Option<String>)> = connection
            .query_row(
                "SELECT full_name, push_name FROM contacts WHERE id = ?1",
                [&id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;

        let (full_name, push_name) = names.unwrap_or_default();

        Ok(choose_name(&id, None, full_name, push_name))
    }
}

pub fn resolve_id(connection: &Connection, id: &str) -> Result<String> {
    if !id.ends_with("@lid") {
        return Ok(id.to_string());
    }

    let phone = connection
        .query_row("SELECT phone FROM id_links WHERE lid = ?1", [id], |row| {
            row.get(0)
        })
        .optional()?;

    Ok(phone.unwrap_or_else(|| id.to_string()))
}

pub fn choose_name(
    id: &str,
    chat_name: Option<String>,
    full_name: Option<String>,
    push_name: Option<String>,
) -> String {
    if let Some(name) = full_name.or(chat_name) {
        return name;
    }

    // same mark the phone app uses for a name you did not save yourself
    if let Some(name) = push_name {
        return format!("~{name}");
    }

    let Some((user, server)) = id.split_once('@') else {
        return id.to_string();
    };

    match server {
        "s.whatsapp.net" => format!("+{user}"),
        "g.us" => "Unnamed group".to_string(),
        _ => "Unknown contact".to_string(),
    }
}
