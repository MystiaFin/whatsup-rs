use rusqlite::{Connection, OptionalExtension, Result, params};

use super::Store;
use crate::phone::format_phone;

// someone from the address book
#[derive(Debug, Clone, PartialEq)]
pub struct Contact {
    pub id: String,
    pub name: String,
}

impl Store {
    // by name, only people i gave one
    pub fn contacts(&self) -> Result<Vec<Contact>> {
        let connection = self.lock();
        let mut statement = connection.prepare_cached(
            "SELECT id, full_name FROM contacts
             WHERE full_name <> '' AND (id LIKE '%@s.whatsapp.net' OR id LIKE '%@lid')",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(Contact {
                id: row.get(0)?,
                name: row.get(1)?,
            })
        })?;
        let mut contacts: Vec<Contact> = rows.collect::<Result<_>>()?;

        contacts.sort_by_cached_key(|contact| contact.name.to_lowercase());

        Ok(contacts)
    }

    // none when it is only the name they gave themselves, or none at all
    pub fn saved_name(&self, id: &str) -> Result<Option<String>> {
        let connection = self.lock();
        let id = resolve_id(&connection, id)?;

        let name = connection
            .query_row("SELECT full_name FROM contacts WHERE id = ?1", [id], |row| row.get(0))
            .optional()?;

        Ok(name.flatten())
    }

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

    // The name people pick for themselves, used when they are not in the address book.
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

    // Phone id when it is known, otherwise the id itself.
    pub fn resolve(&self, id: &str) -> Result<String> {
        resolve_id(&self.lock(), id)
    }

    pub fn display_name(&self, id: &str) -> Result<String> {
        name_of(&self.lock(), id)
    }
}

pub fn name_of(connection: &Connection, id: &str) -> Result<String> {
    let id = resolve_id(connection, id)?;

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
        "s.whatsapp.net" => format_phone(user),
        "g.us" => "Unnamed group".to_string(),
        _ => "Unknown contact".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn contacts_are_people_i_named_myself() {
        let store = Store::open(Path::new(":memory:")).unwrap();
        store.set_full_name("2@s.whatsapp.net", "ana").unwrap();
        store.set_full_name("1@s.whatsapp.net", "Budi").unwrap();
        store.set_push_name("3@s.whatsapp.net", "Citra").unwrap();
        store.set_full_name("4@s.whatsapp.net", "").unwrap();

        let names: Vec<_> = store.contacts().unwrap().into_iter().map(|contact| contact.name).collect();

        assert_eq!(names, ["ana", "Budi"]);
    }

    #[test]
    fn a_new_group_is_in_the_list_without_a_message() {
        let store = Store::open(Path::new(":memory:")).unwrap();
        store.add_empty_chat("5@g.us", "Climbing", 7).unwrap();

        let chats = store.chats().unwrap();
        assert_eq!(chats.len(), 1);
        assert_eq!((chats[0].name.as_str(), chats[0].last_at), ("Climbing", 7));
    }
}
