use rusqlite::{Result, params};

use super::Store;
use super::contacts::{choose_name, resolve_id};
use super::mentions::name_mentions;
use super::messages::{DELETED, read_mentions};

// A message that contains the text someone looked for.
#[derive(Debug, Clone)]
pub struct Hit {
    pub chat: String,
    pub chat_name: String,
    pub sender_name: String,
    pub from_me: bool,
    pub id: String,
    pub text: String,
    pub sent_at: i64,
}

impl Store {
    // The newest messages with this text, in one chat or in all of them.
    pub fn search(&self, text: &str, chat: Option<&str>, limit: u32) -> Result<Vec<Hit>> {
        let connection = self.lock();
        let chat = chat.map(|chat| resolve_id(&connection, chat)).transpose()?;

        // the text of a sticker is a label from the app, nobody wrote it
        let mut statement = connection.prepare_cached(
            "SELECT m.chat, c.name, p.full_name, p.push_name,
                    COALESCE(l.phone, m.sender), s.full_name, s.push_name,
                    m.from_me, m.id,
                    CASE WHEN m.text LIKE ?1 ESCAPE '\\' THEN m.text ELSE m.file_name END,
                    m.sent_at, CASE WHEN instr(m.text, '@') THEN m.proto END, m.edited
             FROM messages m
             LEFT JOIN chats c ON c.id = m.chat
             LEFT JOIN contacts p ON p.id = m.chat
             LEFT JOIN id_links l ON l.lid = m.sender
             LEFT JOIN contacts s ON s.id = COALESCE(l.phone, m.sender)
             WHERE (m.text LIKE ?1 ESCAPE '\\' OR m.file_name LIKE ?1 ESCAPE '\\')
               AND (?2 IS NULL OR m.chat = ?2)
               AND m.hidden = 0
               AND m.kind NOT IN (2, 3)
               AND NOT (m.kind = 0 AND m.text = ?3)
             ORDER BY m.sent_at DESC, m.rowid DESC
             LIMIT ?4",
        )?;

        let rows = statement.query_map(params![pattern(text), chat, DELETED, limit], |row| {
            let chat: String = row.get(0)?;
            let sender: String = row.get(4)?;
            let text: String = row.get(9)?;
            let mentioned = read_mentions(row, 11)?;

            Ok(Hit {
                chat_name: choose_name(&chat, row.get(1)?, row.get(2)?, row.get(3)?),
                chat,
                sender_name: choose_name(&sender, None, row.get(5)?, row.get(6)?),
                from_me: row.get(7)?,
                id: row.get(8)?,
                text: name_mentions(&connection, &text, mentioned.as_ref(), row.get(12)?)?.text,
                sent_at: row.get(10)?,
            })
        })?;

        rows.collect()
    }
}

// Matches the text anywhere, with the wildcards of sqlite as plain characters.
fn pattern(text: &str) -> String {
    let mut pattern = String::from("%");

    for letter in text.chars() {
        if matches!(letter, '%' | '_' | '\\') {
            pattern.push('\\');
        }

        pattern.push(letter);
    }

    pattern.push('%');

    pattern
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{Kind, NewMessage};
    use std::path::Path;

    const GROUP: &str = "5@g.us";
    const FRIEND: &str = "1@s.whatsapp.net";

    fn add(store: &Store, chat: &str, id: &str, text: &str, sent_at: i64, kind: Kind) {
        store
            .add_message(&NewMessage {
                chat: chat.into(),
                id: id.into(),
                sender: FRIEND.into(),
                from_me: false,
                text: text.into(),
                sent_at,
                kind,
                ..NewMessage::default()
            })
            .unwrap();
    }

    fn found(store: &Store, text: &str, chat: Option<&str>) -> Vec<String> {
        let hits = store.search(text, chat, 50).unwrap();

        hits.into_iter().map(|hit| hit.id).collect()
    }

    fn filled_store() -> Store {
        let store = Store::open(Path::new(":memory:")).unwrap();

        store.set_chat_name(GROUP, "Climbing").unwrap();
        store.set_full_name(FRIEND, "Ana").unwrap();

        add(&store, GROUP, "A", "Hello there", 10, Kind::Text);
        add(&store, FRIEND, "B", "well, hello", 20, Kind::Text);
        add(&store, FRIEND, "C", "100% sure", 30, Kind::Text);
        add(&store, FRIEND, "D", "100 times", 40, Kind::Text);
        add(&store, FRIEND, "E", "snake_case", 50, Kind::Text);
        add(&store, FRIEND, "F", "snake case", 50, Kind::Text);
        add(&store, FRIEND, "G", r"C:\files", 60, Kind::Text);
        add(&store, FRIEND, "H", "a photo of files", 70, Kind::Photo);
        add(&store, FRIEND, "I", "[sticker]", 80, Kind::Sticker);
        add(&store, FRIEND, "J", "secret", 90, Kind::Text);
        store.delete_message(FRIEND, "J", FRIEND, false).unwrap();

        store
    }

    #[test]
    fn search_looks_in_one_chat_or_all_newest_first() {
        let store = filled_store();

        assert_eq!(found(&store, "hello", None), ["B", "A"]);
        assert_eq!(found(&store, "hello", Some(GROUP)), ["A"]);
        assert_eq!(found(&store, "files", None), ["H", "G"]);
        assert_eq!(store.search("hello", None, 1).unwrap().len(), 1);

        let hit = &store.search("hello", Some(GROUP), 50).unwrap()[0];
        assert_eq!(hit.chat_name, "Climbing");
        assert_eq!(hit.sender_name, "Ana");
    }

    #[test]
    fn wildcards_are_plain_characters() {
        let store = filled_store();

        assert_eq!(found(&store, "0%", None), ["C"]);
        assert_eq!(found(&store, "e_c", None), ["E"]);
        assert_eq!(found(&store, r"C:\f", None), ["G"]);
    }

    #[test]
    fn labels_of_the_app_are_not_found() {
        let store = filled_store();

        assert!(found(&store, "sticker", None).is_empty());
        assert!(found(&store, "deleted", None).is_empty());
        assert!(found(&store, "secret", None).is_empty());
    }

    #[test]
    fn messages_can_end_before_the_newest() {
        let store = filled_store();
        let row = |id| store.message_row(FRIEND, id).unwrap().unwrap();
        let ids = |until| {
            let messages = store.messages(FRIEND, 3, until).unwrap();

            messages.into_iter().map(|message| message.id).collect::<Vec<_>>()
        };

        // E and F are from the same second, F was stored later
        assert_eq!(ids(None), ["H", "I", "J"]);
        assert_eq!(ids(Some(row("F"))), ["D", "E", "F"]);
        assert_eq!(ids(Some(row("E"))), ["C", "D", "E"]);

        assert_eq!(store.later_row(FRIEND, row("D"), 2).unwrap(), Some(row("F")));
        assert_eq!(store.later_row(FRIEND, row("H"), 2).unwrap(), None);
        assert_eq!(store.message_row(FRIEND, "A").unwrap(), None);
    }
}
