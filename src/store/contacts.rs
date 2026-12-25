use rusqlite::{Connection, OptionalExtension, Result, params};

use super::Store;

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
