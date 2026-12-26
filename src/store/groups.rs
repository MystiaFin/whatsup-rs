use rusqlite::{Result, params};

use super::Store;
use super::contacts::{choose_name, resolve_id};

// more do not fit in one line
const NAMED_MEMBERS: u32 = 12;

// a group that someone else is in too
#[derive(Debug, Clone, PartialEq)]
pub struct CommonGroup {
    pub id: String,
    pub name: String,
    // as many names as fit in one line
    pub members: String,
}

impl Store {
    // everyone but me
    pub fn set_group_members(&self, group: &str, people: &[String]) -> Result<()> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;

        transaction.execute("DELETE FROM group_members WHERE chat = ?1", [group])?;

        for person in people {
            transaction.execute(
                "INSERT OR IGNORE INTO group_members (chat, person) VALUES (?1, ?2)",
                [group, person.as_str()],
            )?;
        }

        transaction.commit()
    }

    // the one with the newest message first
    pub fn common_groups(&self, person: &str) -> Result<Vec<CommonGroup>> {
        let groups: Vec<(String, Option<String>)> = {
            let connection = self.lock();
            let person = resolve_id(&connection, person)?;
            let mut statement = connection.prepare_cached(
                "SELECT c.id, c.name FROM chats c
                 WHERE c.has_left = 0 AND c.id IN (
                     SELECT chat FROM group_members
                     WHERE person = ?1 OR person IN (SELECT lid FROM id_links WHERE phone = ?1))
                 ORDER BY (SELECT MAX(sent_at) FROM messages WHERE chat = c.id) DESC, c.name",
            )?;
            let rows = statement.query_map([person], |row| Ok((row.get(0)?, row.get(1)?)))?;

            rows.collect::<Result<_>>()?
        };
        let mut common = Vec::new();

        for (id, name) in groups {
            common.push(CommonGroup {
                members: self.member_names(&id)?.join(", "),
                name: choose_name(&id, name, None, None),
                id,
            });
        }

        Ok(common)
    }

    // people i gave a name first
    fn member_names(&self, group: &str) -> Result<Vec<String>> {
        let connection = self.lock();
        let mut statement = connection.prepare_cached(
            "SELECT COALESCE(l.phone, g.person), p.full_name, p.push_name
             FROM group_members g
             LEFT JOIN id_links l ON l.lid = g.person
             LEFT JOIN contacts p ON p.id = COALESCE(l.phone, g.person)
             WHERE g.chat = ?1
             ORDER BY p.full_name IS NULL, p.push_name IS NULL,
                      LOWER(COALESCE(p.full_name, p.push_name))
             LIMIT ?2",
        )?;
        let names = statement.query_map(params![group, NAMED_MEMBERS], |row| {
            let id: String = row.get(0)?;

            Ok(choose_name(&id, None, row.get(1)?, row.get(2)?))
        })?;

        names.collect()
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    const ANA: &str = "1@s.whatsapp.net";

    #[test]
    fn groups_in_common_name_who_i_know_first() {
        let store = Store::open(Path::new(":memory:")).unwrap();
        let people = ["2@s.whatsapp.net", "9@lid", "3@s.whatsapp.net"].map(String::from);

        for (id, name) in [("5@g.us", "Climbing"), ("6@g.us", "Left"), ("7@g.us", "Without her")] {
            store.set_chat_name(id, name).unwrap();
        }

        store.set_group_members("5@g.us", &people).unwrap();
        store.set_group_members("6@g.us", &people).unwrap();
        store.set_group_members("7@g.us", &people[..1]).unwrap();
        store.set_left("6@g.us", true).unwrap();
        store.set_push_name("2@s.whatsapp.net", "Bima").unwrap();
        store.set_full_name(ANA, "Ana").unwrap();
        // the group knows her by the other id
        store.link_ids("9@lid", ANA).unwrap();

        let expected = CommonGroup {
            id: "5@g.us".into(),
            name: "Climbing".into(),
            members: "Ana, ~Bima, +3".into(),
        };
        assert_eq!(store.common_groups(ANA).unwrap(), [expected]);
    }
}
