use std::path::PathBuf;

use rusqlite::{Connection, Result, params};

use super::Store;
use super::contacts::resolve_id;
use super::messages::{DELETED, Kind, Status};
use super::receipts::apply_early_receipts;
use super::removal::{mark_deleted, remove_file};

// one message that came twice, once for each id of the same person
struct Twins {
    kept_row: i64,
    dropped_row: i64,
    is_deleted: bool,
    // whether the kept one was downloaded
    has_file: bool,
    // none when it was not downloaded
    dropped_path: Option<PathBuf>,
}

impl Store {
    // Records that both ids are the same person and joins what was stored apart.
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

        let unused_files = join_messages(&transaction, lid, phone)?;
        join_chats(&transaction, lid, phone)?;
        join_people(&transaction, lid, phone)?;
        join_receipts(&transaction, lid, phone)?;

        transaction.commit()?;

        for path in unused_files {
            remove_file(path);
        }

        Ok(())
    }
}

// returns the files that belong to no message any more
fn join_messages(connection: &Connection, lid: &str, phone: &str) -> Result<Vec<PathBuf>> {
    let mut unused_files = Vec::new();

    for twins in find_twins(connection, lid, phone)? {
        join_twins(connection, twins, &mut unused_files)?;
    }

    connection.execute(
        "UPDATE messages SET chat = ?2 WHERE chat = ?1",
        params![lid, phone],
    )?;

    connection.execute("UPDATE calls SET chat = ?2 WHERE chat = ?1", params![lid, phone])?;

    connection.execute(
        "UPDATE OR REPLACE system_messages SET chat = ?2 WHERE chat = ?1",
        params![lid, phone],
    )?;

    Ok(unused_files)
}

fn find_twins(connection: &Connection, lid: &str, phone: &str) -> Result<Vec<Twins>> {
    let mut statement = connection.prepare(
        "SELECT kept.rowid, dropped.rowid,
                (kept.kind = ?3 AND kept.text = ?4) OR (dropped.kind = ?3 AND dropped.text = ?4),
                kept.image_path IS NOT NULL, dropped.image_path
         FROM messages AS dropped
         JOIN messages AS kept ON kept.chat = ?2 AND kept.id = dropped.id
         WHERE dropped.chat = ?1",
    )?;

    let twins = statement.query_map(
        params![lid, phone, Kind::Text.to_number(), DELETED],
        |row| {
            Ok(Twins {
                kept_row: row.get(0)?,
                dropped_row: row.get(1)?,
                is_deleted: row.get(2)?,
                has_file: row.get(3)?,
                dropped_path: row.get::<_, Option<String>>(4)?.map(PathBuf::from),
            })
        },
    )?;

    twins.collect()
}

// each can have something the other one lacks
fn join_twins(
    connection: &Connection,
    twins: Twins,
    unused_files: &mut Vec<PathBuf>,
) -> Result<()> {
    let Twins {
        kept_row,
        dropped_row,
        is_deleted,
        has_file,
        dropped_path,
    } = twins;

    // whatever else differs, a message must not stay longer than its author wanted
    connection.execute(
        "UPDATE messages AS kept
         SET expires_at = COALESCE(kept.expires_at, dropped.expires_at)
         FROM messages AS dropped WHERE kept.rowid = ?1 AND dropped.rowid = ?2",
        [kept_row, dropped_row],
    )?;

    if is_deleted {
        unused_files.extend(mark_deleted(connection, kept_row)?);
        unused_files.extend(dropped_path);

        return drop_row(connection, dropped_row);
    }

    let joined = connection.execute(
        "UPDATE messages AS kept
         SET proto = COALESCE(kept.proto, dropped.proto),
             image = COALESCE(kept.image, dropped.image),
             image_path = COALESCE(kept.image_path, dropped.image_path),
             kind = CASE WHEN kept.image IS NULL THEN dropped.kind ELSE kept.kind END,
             played = MAX(kept.played, dropped.played),
             starred = MAX(kept.starred, dropped.starred),
             hidden = MAX(kept.hidden, dropped.hidden),
             status = MAX(kept.status, dropped.status),
             quote_id = COALESCE(kept.quote_id, dropped.quote_id),
             quote_sender = COALESCE(kept.quote_sender, dropped.quote_sender),
             quote_text = COALESCE(kept.quote_text, dropped.quote_text)
         FROM messages AS dropped
         WHERE kept.rowid = ?1 AND dropped.rowid = ?2 AND dropped.from_me = kept.from_me
           AND (kept.kind = dropped.kind OR (kept.kind IN (2, 3) AND dropped.kind IN (2, 3)))",
        [kept_row, dropped_row],
    )?;

    let is_file_taken_over = joined > 0 && !has_file;

    if !is_file_taken_over {
        unused_files.extend(dropped_path);
    }

    drop_row(connection, dropped_row)
}

fn drop_row(connection: &Connection, row: i64) -> Result<()> {
    connection.execute("DELETE FROM messages WHERE rowid = ?1", [row])?;

    Ok(())
}

fn join_chats(connection: &Connection, lid: &str, phone: &str) -> Result<()> {
    connection.execute(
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
    connection.execute("DELETE FROM chats WHERE id = ?1", [lid])?;

    Ok(())
}

fn join_people(connection: &Connection, lid: &str, phone: &str) -> Result<()> {
    connection.execute(
        "INSERT INTO contacts (id, full_name, push_name)
         SELECT ?2, full_name, push_name FROM contacts WHERE id = ?1
         ON CONFLICT (id) DO UPDATE SET
             full_name = COALESCE(full_name, excluded.full_name),
             push_name = COALESCE(push_name, excluded.push_name)",
        params![lid, phone],
    )?;
    connection.execute("DELETE FROM contacts WHERE id = ?1", [lid])?;

    for column in ["chat", "sender"] {
        connection.execute(
            &format!("UPDATE OR IGNORE reactions SET {column} = ?2 WHERE {column} = ?1"),
            params![lid, phone],
        )?;
    }

    connection.execute("DELETE FROM reactions WHERE chat = ?1 OR sender = ?1", [lid])?;

    // the picture is looked up again under the phone id
    connection.execute("DELETE FROM avatars WHERE id = ?1", [lid])?;

    Ok(())
}

// the ticks of my messages can rise by this
fn join_receipts(connection: &Connection, lid: &str, phone: &str) -> Result<()> {
    let moved = find_unread_with_receipts(connection, lid, phone)?;

    // when both have a time, the first one counts
    connection.execute(
        "INSERT INTO receipts (chat, message, sender, delivered_at, read_at, played_at)
         SELECT CASE chat WHEN ?1 THEN ?2 ELSE chat END, message,
                CASE sender WHEN ?1 THEN ?2 ELSE sender END,
                delivered_at, read_at, played_at
         FROM receipts WHERE chat = ?1 OR sender = ?1
         ON CONFLICT (chat, message, sender) DO UPDATE SET
             delivered_at = COALESCE(MIN(delivered_at, excluded.delivered_at),
                                     delivered_at, excluded.delivered_at),
             read_at = COALESCE(MIN(read_at, excluded.read_at), read_at, excluded.read_at),
             played_at = COALESCE(MIN(played_at, excluded.played_at),
                                  played_at, excluded.played_at)",
        params![lid, phone],
    )?;
    connection.execute("DELETE FROM receipts WHERE chat = ?1 OR sender = ?1", [lid])?;

    for (chat, message) in moved {
        apply_early_receipts(connection, &chat, &message)?;
    }

    Ok(())
}

// the newest first, who read that one has seen the others
fn find_unread_with_receipts(
    connection: &Connection,
    lid: &str,
    phone: &str,
) -> Result<Vec<(String, String)>> {
    let mut statement = connection.prepare(
        "SELECT DISTINCT mine.chat, mine.id
         FROM receipts
         JOIN messages AS mine
           ON mine.id = receipts.message
          AND mine.chat = CASE receipts.chat WHEN ?1 THEN ?2 ELSE receipts.chat END
         WHERE (receipts.chat = ?1 OR receipts.sender = ?1)
           AND mine.from_me = 1 AND mine.status < ?3
         ORDER BY mine.sent_at DESC",
    )?;

    let messages = statement.query_map(params![lid, phone, Status::Read.to_number()], |row| {
        Ok((row.get(0)?, row.get(1)?))
    })?;

    messages.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{NewMessage, Quote, Seen};
    use std::path::Path;

    const LID: &str = "9@lid";
    const PHONE: &str = "1@s.whatsapp.net";

    fn message(chat: &str, id: &str) -> NewMessage {
        NewMessage {
            chat: chat.into(),
            id: id.into(),
            sender: chat.into(),
            text: String::from("halo"),
            ..NewMessage::default()
        }
    }

    fn write_file(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("whatsup-rs-{}-{name}", std::process::id()));
        std::fs::write(&path, "photo").expect("failed to write");

        path
    }

    #[test]
    fn two_copies_become_one_with_all_that_belongs_to_it() {
        let store = Store::open(Path::new(":memory:")).expect("failed to open store");
        store.add_message(&message(PHONE, "A")).expect("failed to add");

        let mut complete = message(LID, "A");
        complete.expires_at = Some(200);
        complete.quote = Some(Quote {
            id: String::from("Q"),
            sender: PHONE.into(),
            text: String::from("quoted"),
        });
        store.add_message(&complete).expect("failed to add");

        let file = write_file("taken-over");
        store.set_media_path(LID, "A", &file).expect("failed to save");

        store.link_ids(LID, PHONE).expect("failed to link");

        let messages = store.messages(PHONE, 9, None).expect("failed to read");
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].media_path.as_ref(), Some(&file));
        assert!(messages[0].quote.is_some());

        assert_eq!(store.remove_expired(200).expect("failed to remove"), 1);
        assert!(!file.exists());
    }

    #[test]
    fn a_deletion_wins_over_the_other_copy() {
        let store = Store::open(Path::new(":memory:")).expect("failed to open store");

        for (deleted, other) in [(LID, PHONE), (PHONE, LID)] {
            let id = format!("deleted in {deleted}");
            let file = write_file("deleted");

            for chat in [deleted, other] {
                store.add_message(&message(chat, &id)).expect("failed to add");
            }

            store.set_media_path(other, &id, &file).expect("failed to save");
            store.delete_message(deleted, &id, deleted, false).expect("failed to delete");
        }

        store.link_ids(LID, PHONE).expect("failed to link");

        let messages = store.messages(PHONE, 9, None).expect("failed to read");
        assert_eq!(messages.len(), 2);
        assert!(messages.iter().all(|message| message.is_deleted()));
        assert!(!std::env::temp_dir().join(format!("whatsup-rs-{}-deleted", std::process::id())).exists());
    }

    #[test]
    fn a_file_that_both_have_is_kept_once() {
        let store = Store::open(Path::new(":memory:")).expect("failed to open store");
        let files = [write_file("kept"), write_file("dropped")];

        for (chat, file) in [PHONE, LID].into_iter().zip(&files) {
            store.add_message(&message(chat, "A")).expect("failed to add");
            store.set_media_path(chat, "A", file).expect("failed to save");
        }

        store.link_ids(LID, PHONE).expect("failed to link");

        assert!(files[0].exists());
        assert!(!files[1].exists());
        std::fs::remove_file(&files[0]).expect("failed to clean up");
    }

    #[test]
    fn receipts_of_both_ids_are_joined_and_raise_the_ticks() {
        let store = Store::open(Path::new(":memory:")).expect("failed to open store");
        let mine = NewMessage {
            from_me: true,
            sender: String::from("me"),
            ..message(PHONE, "A")
        };
        store.add_message(&mine).expect("failed to add");

        let delivered = |at| Seen { delivered_at: Some(at), ..Seen::default() };
        let early = Seen { read_at: Some(7), ..delivered(5) };
        store.add_receipt(PHONE, "A", PHONE, delivered(6)).expect("failed to add");
        store.add_receipt(LID, "A", LID, early).expect("failed to add");

        store.link_ids(LID, PHONE).expect("failed to link");

        let receivers = store.receivers(PHONE, "A").expect("failed to read");
        assert_eq!(receivers.len(), 1);
        assert_eq!(receivers[0].seen, early);

        let messages = store.messages(PHONE, 9, None).expect("failed to read");
        assert_eq!(messages[0].status, Status::Read);
    }

    #[test]
    fn a_member_with_two_ids_raises_the_ticks_of_a_group() {
        const GROUP: &str = "7@g.us";

        let store = Store::open(Path::new(":memory:")).expect("failed to open store");
        let mine = NewMessage {
            from_me: true,
            sender: String::from("me"),
            ..message(GROUP, "A")
        };
        store.add_message(&mine).expect("failed to add");
        store.set_other_members(GROUP, 1).expect("failed to set");

        let read = Seen { read_at: Some(7), ..Seen::default() };
        store.add_receipt(GROUP, "A", LID, read).expect("failed to add");
        store.link_ids(LID, PHONE).expect("failed to link");

        let messages = store.messages(GROUP, 9, None).expect("failed to read");
        assert_eq!(messages[0].status, Status::Read);
    }

    #[test]
    fn a_voice_message_that_was_heard_stays_so() {
        let store = Store::open(Path::new(":memory:")).expect("failed to open store");

        for (chat, is_played) in [(PHONE, false), (LID, true)] {
            let voice = NewMessage {
                kind: Kind::Voice,
                is_played,
                ..message(chat, "A")
            };
            store.add_message(&voice).expect("failed to add");
        }

        store.link_ids(LID, PHONE).expect("failed to link");
        assert!(store.messages(PHONE, 9, None).expect("failed to read")[0].is_played);
    }
}
