use rusqlite::{Result, params};

use super::super::Store;
use super::{ME, Message, QUESTION, read_message};

// what the page about a chat gathers from all of its messages
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Collection {
    // photos and videos that can be shown
    Media,
    Links,
    Documents,
    Starred,
}

impl Collection {
    // the first half of each is word for word what its index in migrate.rs covers
    fn condition(self) -> &'static str {
        match self {
            Collection::Media => {
                "m.kind IN (1, 4, 5, 8, 12) AND m.kind <> 8
                 AND (m.image IS NOT NULL OR m.image_path IS NOT NULL)"
            }
            Collection::Links => "instr(m.text, '://') > 0",
            Collection::Documents => "m.kind IN (1, 4, 5, 8, 12) AND m.kind = 8",
            Collection::Starred => "m.starred = 1",
        }
    }
}

impl Store {
    // the newest first, none for those of all chats
    pub fn collect(&self, chat: Option<&str>, collection: Collection, limit: u32) -> Result<Vec<Message>> {
        let connection = self.lock();
        let condition = collection.condition();
        let place = if chat.is_some() { "m.chat = ?1" } else { "?1 IS NULL" };
        let mut statement = connection.prepare_cached(&format!(
            "{QUESTION}
             WHERE {place} AND m.hidden = 0 AND {condition}
             ORDER BY m.sent_at DESC, m.rowid DESC
             LIMIT ?2"
        ))?;
        let now = chrono::Utc::now().timestamp();
        let nothing: Option<i64> = None;
        let messages = statement.query_map(params![chat, limit, nothing, now, ME], |row| read_message(&connection, row))?;

        messages.collect()
    }

    pub fn count(&self, chat: &str, collection: Collection) -> Result<u32> {
        let condition = collection.condition();
        let question = format!(
            "SELECT COUNT(*) FROM messages m WHERE m.chat = ?1 AND m.hidden = 0 AND {condition}"
        );

        self.lock()
            .prepare_cached(&question)?
            .query_row([chat], |row| row.get(0))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::store::{Kind, Media, NewMessage};

    const FRIEND: &str = "1@s.whatsapp.net";

    #[test]
    fn a_chat_knows_what_was_shared_in_it() {
        let store = Store::open(Path::new(":memory:")).unwrap();
        let lines = [
            ("a", "halo", Kind::Text),
            ("b", "see https://example.com", Kind::Text),
            ("c", "", Kind::Photo),
            ("d", "with https://example.com", Kind::Video),
            ("e", "", Kind::Document),
            ("f", "", Kind::Voice),
        ];

        for (sent_at, (id, text, kind)) in (0..).zip(lines) {
            let has_file = kind.has_file();
            let message = NewMessage {
                chat: FRIEND.into(),
                id: id.into(),
                sender: FRIEND.into(),
                text: text.into(),
                sent_at,
                kind,
                media: has_file.then(|| Media { proto: Some(vec![1]), ..Media::default() }),
                ..NewMessage::default()
            };

            store.add_message(&message).unwrap();
        }

        store.set_starred(FRIEND, "a", true).unwrap();

        for (collection, expected) in [
            (Collection::Media, vec!["d", "c"]),
            (Collection::Links, vec!["d", "b"]),
            (Collection::Documents, vec!["e"]),
            (Collection::Starred, vec!["a"]),
        ] {
            let found = store.collect(Some(FRIEND), collection, 9).unwrap();
            let ids: Vec<_> = found.iter().map(|message| message.id.as_str()).collect();

            assert_eq!(ids, expected);
            assert_eq!(store.collect(None, collection, 9).unwrap().len(), expected.len());
            assert_eq!(store.count(FRIEND, collection).unwrap() as usize, expected.len());
        }
    }

    #[test]
    fn nothing_has_to_be_searched_for_in_all_messages() {
        let store = Store::open(Path::new(":memory:")).unwrap();
        let indexes = [
            (Collection::Media, "shared_files"),
            (Collection::Links, "messages_with_links"),
            (Collection::Documents, "shared_files"),
            (Collection::Starred, "starred_messages"),
        ];

        for (collection, index) in indexes {
            let question = format!(
                "EXPLAIN QUERY PLAN SELECT COUNT(*) FROM messages m WHERE m.chat = 'x' AND {}",
                collection.condition()
            );
            let plan: String = store
                .lock()
                .query_row(&question, [], |row| row.get(3))
                .unwrap();

            assert!(plan.contains(index), "{plan}");
        }
    }
}
