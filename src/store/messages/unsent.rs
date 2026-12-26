use rusqlite::{Connection, OptionalExtension, Result, params};

use super::super::Store;
use super::super::contacts::resolve_id;
use super::Status;

// what whatsapp confirmed
#[derive(Debug)]
pub struct Sent<'a> {
    pub proto: &'a [u8],
    // the keys of the file, none when there is no file
    pub keys: Option<&'a [u8]>,
    // seconds until it disappears, none when it stays
    pub timer: Option<u32>,
}

// a message has its final id from the start. sent twice with the same id, it still
// arrives once
impl Store {
    pub fn chats_with_unsent(&self) -> Result<Vec<String>> {
        let connection = self.lock();

        // the index in migrate.rs is for exactly this
        let mut statement = connection.prepare_cached(
            "SELECT DISTINCT chat FROM messages WHERE status = 1 AND hidden = 0",
        )?;
        let chats = statement.query_map([], |row| row.get(0))?;

        chats.collect()
    }

    // the id of the one that was written first. a hidden one was deleted by the user
    pub fn next_unsent(&self, chat: &str) -> Result<Option<String>> {
        let connection = self.lock();
        let chat = resolve_id(&connection, chat)?;

        connection
            .query_row(
                "SELECT id FROM messages
                 WHERE chat = ?1 AND status = 1 AND hidden = 0
                 ORDER BY rowid LIMIT 1",
                [chat],
                |row| row.get(0),
            )
            .optional()
    }

    // false once it was sent, failed or deleted by the user
    pub fn is_waiting(&self, chat: &str, id: &str) -> Result<bool> {
        let connection = self.lock();
        let chat = resolve_id(&connection, chat)?;

        connection.query_row(
            "SELECT EXISTS (
                 SELECT 1 FROM messages
                 WHERE chat = ?1 AND id = ?2 AND status = 1 AND hidden = 0
             )",
            [chat.as_str(), id],
            |row| row.get(0),
        )
    }

    pub fn finish_send(&self, chat: &str, id: &str, sent: &Sent) -> Result<()> {
        let connection = self.lock();
        let chat = resolve_id(&connection, chat)?;

        // a receipt can be faster and already say more
        connection.execute(
            "UPDATE messages
             SET status = MAX(status, ?3), proto = ?4, image = COALESCE(?5, image),
                 expires_at = unixepoch() + ?6
             WHERE chat = ?1 AND id = ?2 AND from_me = 1",
            params![
                chat,
                id,
                Status::Sent.to_number(),
                sent.proto,
                sent.keys,
                sent.timer
            ],
        )?;

        Ok(())
    }

    pub fn fail_send(&self, chat: &str, id: &str) -> Result<()> {
        change_status(&self.lock(), chat, id, Status::Sending, Status::Failed)
    }

    pub fn send_again(&self, chat: &str, id: &str) -> Result<()> {
        change_status(&self.lock(), chat, id, Status::Failed, Status::Sending)
    }
}

fn change_status(
    connection: &Connection,
    chat: &str,
    id: &str,
    from: Status,
    to: Status,
) -> Result<()> {
    let chat = resolve_id(connection, chat)?;

    connection.execute(
        "UPDATE messages SET status = ?4
         WHERE chat = ?1 AND id = ?2 AND from_me = 1 AND status = ?3",
        params![chat, id, from.to_number(), to.to_number()],
    )?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{ME, NewMessage};
    use std::path::Path;

    const ANA: &str = "1@s.whatsapp.net";

    fn store_with_unsent(ids: &[&str]) -> Store {
        let store = Store::open(Path::new(":memory:")).expect("failed to open store");

        for id in ids {
            let message = NewMessage {
                chat: ANA.into(),
                id: String::from(*id),
                sender: ME.into(),
                from_me: true,
                status: Status::Sending,
                ..NewMessage::default()
            };
            store.add_message(&message).expect("failed to add");
        }

        store
    }

    fn read_next(store: &Store) -> Option<String> {
        store.next_unsent(ANA).expect("failed to read")
    }

    fn confirm(store: &Store, id: &str) {
        let sent = Sent {
            proto: &[1],
            keys: None,
            timer: Some(60),
        };

        store.finish_send(ANA, id, &sent).expect("failed to finish");
    }

    #[test]
    fn messages_leave_in_the_order_they_were_written() {
        let store = store_with_unsent(&["C", "A", "B"]);
        let chats = store.chats_with_unsent().expect("failed to read");
        assert_eq!(chats, [ANA]);

        let mut order = Vec::new();

        while let Some(id) = read_next(&store) {
            confirm(&store, &id);
            order.push(id);
        }

        assert_eq!(order, ["C", "A", "B"]);
        assert!(store.chats_with_unsent().expect("failed to read").is_empty());
    }

    #[test]
    fn a_failed_message_waits_for_the_user_and_keeps_its_id() {
        let store = store_with_unsent(&["A", "B"]);

        store.fail_send(ANA, "A").expect("failed to mark");
        assert_eq!(read_next(&store).as_deref(), Some("B"));

        store.send_again(ANA, "A").expect("failed to queue");
        assert_eq!(read_next(&store).as_deref(), Some("A"));
    }

    // the answer got lost, but the other phone says that it arrived
    #[test]
    fn a_receipt_counts_as_an_answer() {
        let store = store_with_unsent(&["A"]);
        store
            .raise_status(ANA, "A", Status::Read)
            .expect("failed to raise");
        assert_eq!(read_next(&store), None);

        // neither a late answer nor a late failure takes that back
        confirm(&store, "A");
        store.fail_send(ANA, "A").expect("failed to mark");

        let messages = store.messages(ANA, 1, None).expect("failed to read");
        assert_eq!(messages[0].status, Status::Read);
    }

    #[test]
    fn only_an_unsent_message_is_dropped() {
        let store = store_with_unsent(&["A", "B"]);
        confirm(&store, "A");

        assert!(!store.remove_unsent(ANA, "A").expect("failed to remove"));
        assert!(store.remove_unsent(ANA, "B").expect("failed to remove"));
        assert_eq!(store.messages(ANA, 9, None).expect("failed to read").len(), 1);
    }

    #[test]
    fn the_time_of_a_disappearing_message_starts_when_it_is_sent() {
        let store = store_with_unsent(&["A"]);
        let now = chrono::Utc::now().timestamp();
        confirm(&store, "A");

        assert_eq!(store.remove_expired(now + 50).expect("failed to remove"), 0);
        assert_eq!(store.remove_expired(now + 70).expect("failed to remove"), 1);
    }
}
