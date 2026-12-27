use rusqlite::{Connection, Result, params};

use super::Store;
use super::contacts::{Contact, choose_name, resolve_id};

// there when the phone sent its list once. without it a change here would empty the list there
const KNOWN: &str = "favorites_known";

impl Store {
    pub fn knows_favorites(&self) -> Result<bool> {
        Ok(self.setting(KNOWN)?.is_some())
    }

    // the phone was asked, and what it has is stored
    pub fn note_favorites_known(&self) -> Result<()> {
        self.set_setting(KNOWN, "1")
    }

    // the whole list in the order of the phone, with the ids it uses
    pub fn set_favorites(&self, ids: &[String]) -> Result<()> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;

        transaction.execute("DELETE FROM favorites", [])?;

        for (place, id) in ids.iter().enumerate() {
            transaction.execute(
                "INSERT OR IGNORE INTO favorites (id, place) VALUES (?1, ?2)",
                params![id, place as i64],
            )?;
        }

        transaction.commit()?;
        drop(connection);

        self.note_favorites_known()
    }

    // the list as it has to be sent. the address is how whatsapp knows the chat
    pub fn favorites_with(&self, chat: &str, address: &str, is_favorite: bool) -> Result<Vec<String>> {
        let connection = self.lock();
        let chat = resolve_id(&connection, chat)?;
        let mut ids = Vec::new();
        let mut is_there = false;

        for id in read_ids(&connection)? {
            let is_same = resolve_id(&connection, &id)? == chat;

            is_there |= is_same;

            if is_favorite || !is_same {
                ids.push(id);
            }
        }

        if is_favorite && !is_there {
            ids.push(String::from(address));
        }

        Ok(ids)
    }

    pub fn favorites(&self) -> Result<Vec<Contact>> {
        let connection = self.lock();
        let mut statement = connection.prepare_cached(
            "SELECT COALESCE(l.phone, f.id) AS chat, c.name, p.full_name, p.push_name
             FROM favorites f
             LEFT JOIN id_links l ON l.lid = f.id
             LEFT JOIN chats c ON c.id = COALESCE(l.phone, f.id)
             LEFT JOIN contacts p ON p.id = COALESCE(l.phone, f.id)
             ORDER BY f.place",
        )?;
        let rows = statement.query_map([], |row| {
            let id: String = row.get(0)?;
            let name = choose_name(&id, row.get(1)?, row.get(2)?, row.get(3)?);

            Ok(Contact { id, name })
        })?;

        rows.collect()
    }
}

// as the phone wrote them
fn read_ids(connection: &Connection) -> Result<Vec<String>> {
    connection
        .prepare_cached("SELECT id FROM favorites ORDER BY place")?
        .query_map([], |row| row.get(0))?
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    const ANA: &str = "1@s.whatsapp.net";
    const BIMA: &str = "2@s.whatsapp.net";

    #[test]
    fn a_change_keeps_the_rest_of_the_list() {
        let store = Store::open(Path::new(":memory:")).unwrap();
        assert!(!store.knows_favorites().unwrap());

        // the phone can name someone by the private id
        store.set_favorites(&["7@lid".into(), "5@g.us".into()]).unwrap();
        store.link_ids("7@lid", ANA).unwrap();
        assert!(store.knows_favorites().unwrap());

        assert_eq!(store.favorites_with(BIMA, "8@lid", true).unwrap(), ["7@lid", "5@g.us", "8@lid"]);
        assert_eq!(store.favorites_with(ANA, "7@lid", true).unwrap(), ["7@lid", "5@g.us"]);
        assert_eq!(store.favorites_with(ANA, ANA, false).unwrap(), ["5@g.us"]);
        assert_eq!(store.favorites_with(BIMA, BIMA, false).unwrap(), ["7@lid", "5@g.us"]);

        let shown: Vec<String> = store.favorites().unwrap().into_iter().map(|contact| contact.id).collect();
        assert_eq!(shown, [ANA, "5@g.us"]);

        store.clear().unwrap();
        assert!(!store.knows_favorites().unwrap());
        assert!(store.favorites().unwrap().is_empty());
    }
}
