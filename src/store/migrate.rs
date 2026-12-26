use rusqlite::{Connection, Result, params};
use whatsapp_rust::prelude::{ProtoMessage, wa};

use super::messages::add::set_file;
use super::removal::forget_view_once;
use crate::whatsapp::{read_stored_card, read_stored_file, read_wave};

// Only adds things, so an older build can still open the file.
const VERSION_1: &str = "
ALTER TABLE messages ADD COLUMN kind INTEGER NOT NULL DEFAULT 0;
ALTER TABLE messages ADD COLUMN media_width INTEGER;
ALTER TABLE messages ADD COLUMN media_height INTEGER;
ALTER TABLE messages ADD COLUMN quote_id TEXT;
ALTER TABLE messages ADD COLUMN quote_sender TEXT;
ALTER TABLE messages ADD COLUMN quote_text TEXT;

ALTER TABLE chats ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;
ALTER TABLE chats ADD COLUMN archived INTEGER NOT NULL DEFAULT 0;

CREATE TABLE avatars (
    id         TEXT PRIMARY KEY,
    picture_id TEXT,
    path       TEXT,
    checked_at INTEGER NOT NULL
);

CREATE TABLE reactions (
    chat    TEXT NOT NULL,
    message TEXT NOT NULL,
    sender  TEXT NOT NULL,
    emoji   TEXT NOT NULL,
    PRIMARY KEY (chat, message, sender)
);

CREATE TABLE settings (
    name  TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

-- the numbers are the ones in messages.rs, Kind::to_number
UPDATE messages SET kind = 1 WHERE image IS NOT NULL OR image_path IS NOT NULL;
UPDATE messages SET kind = 2 WHERE text = '[sticker]' AND image IS NULL AND image_path IS NULL;

-- pins and archived chats from before this version were never saved
INSERT INTO settings SELECT 'resync_chats', '1' WHERE EXISTS (SELECT 1 FROM messages);
";

const VERSION_2: &str = "
-- the whole message, so nothing is lost that a later version could show
ALTER TABLE messages ADD COLUMN proto BLOB;
ALTER TABLE messages ADD COLUMN starred INTEGER NOT NULL DEFAULT 0;
ALTER TABLE messages ADD COLUMN edited INTEGER NOT NULL DEFAULT 0;
ALTER TABLE messages ADD COLUMN pinned_until INTEGER NOT NULL DEFAULT 0;
-- when a disappearing message has to go, unix seconds
ALTER TABLE messages ADD COLUMN expires_at INTEGER;
-- the phone was asked for this message once
ALTER TABLE messages ADD COLUMN asked INTEGER NOT NULL DEFAULT 0;

CREATE INDEX messages_that_expire ON messages (expires_at) WHERE expires_at IS NOT NULL;

ALTER TABLE chats ADD COLUMN marked_unread INTEGER NOT NULL DEFAULT 0;
ALTER TABLE chats ADD COLUMN mentions INTEGER NOT NULL DEFAULT 0;
-- seconds until new messages disappear, and when that was chosen
ALTER TABLE chats ADD COLUMN timer INTEGER NOT NULL DEFAULT 0;
ALTER TABLE chats ADD COLUMN timer_set_at INTEGER NOT NULL DEFAULT 0;

-- who got my messages, unix seconds
CREATE TABLE receipts (
    chat         TEXT NOT NULL,
    message      TEXT NOT NULL,
    sender       TEXT NOT NULL,
    delivered_at INTEGER,
    read_at      INTEGER,
    played_at    INTEGER,
    PRIMARY KEY (chat, message, sender)
);

-- linking again removed the note of version 1, and nothing acted on it so far
INSERT OR REPLACE INTO settings SELECT 'resync_chats', '1'
    WHERE EXISTS (SELECT 1 FROM messages);
";

// the user can already have version 2, so everything new goes in here
const VERSION_3: &str = "
-- when the newest removed message was sent. keeps an empty chat in the list, 0 for one
-- that was deleted or never used
ALTER TABLE chats ADD COLUMN emptied_at INTEGER NOT NULL DEFAULT 0;
-- the members of a group without me, 0 when nobody asked yet
ALTER TABLE chats ADD COLUMN other_members INTEGER NOT NULL DEFAULT 0;

-- the phone sends its history once. what the app cannot show yet is kept as it came
CREATE TABLE history_parts (
    id        INTEGER PRIMARY KEY,
    sync_type INTEGER NOT NULL,
    size      INTEGER NOT NULL,
    payload   BLOB NOT NULL,
    tries     INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE system_messages (
    chat    TEXT NOT NULL,
    id      TEXT NOT NULL,
    sent_at INTEGER NOT NULL,
    proto   BLOB NOT NULL,
    PRIMARY KEY (chat, id)
);

CREATE TABLE saved_stickers (
    file_hash BLOB PRIMARY KEY,
    favorite  INTEGER NOT NULL,
    used_at   INTEGER NOT NULL,
    weight    REAL NOT NULL,
    proto     BLOB NOT NULL
);

CREATE TABLE calls (
    id         TEXT PRIMARY KEY,
    started_at INTEGER NOT NULL,
    proto      BLOB NOT NULL
);
";

const VERSION_4: &str = "
-- earlier versions gave an unsent message a temporary id and nothing sends it by itself
UPDATE messages SET status = 0 WHERE status = 1;
UPDATE messages SET id = '3EB0' || hex(randomblob(9)) WHERE id LIKE 'local-%';

CREATE INDEX unsent_messages ON messages (chat) WHERE status = 1;

-- deleted by the user, whatsapp does not know it yet
ALTER TABLE messages ADD COLUMN hidden INTEGER NOT NULL DEFAULT 0;
CREATE INDEX hidden_messages ON messages (chat) WHERE hidden = 1;
";

const VERSION_5: &str = "
-- i am no longer in this group
ALTER TABLE chats ADD COLUMN has_left INTEGER NOT NULL DEFAULT 0;
";

const VERSION_6: &str = "
-- what is known about a file before it is here
ALTER TABLE messages ADD COLUMN file_name TEXT;
ALTER TABLE messages ADD COLUMN file_size INTEGER;
ALTER TABLE messages ADD COLUMN seconds INTEGER;
ALTER TABLE messages ADD COLUMN pages INTEGER;
UPDATE messages SET quote_text = CASE quote_text
    WHEN '[video]' THEN 'Video' WHEN '[GIF]' THEN 'GIF' WHEN '[audio]' THEN 'Audio'
    WHEN '[video message]' THEN 'Video message' ELSE 'Voice message' END
WHERE quote_text IN ('[video]', '[GIF]', '[audio]', '[video message]', '[voice message]');
";

const VERSION_7: &str = "
-- how loud a voice message is from its start to its end
ALTER TABLE messages ADD COLUMN wave BLOB;
-- a voice message was heard, by me when i got it and by the other side when i sent it
ALTER TABLE messages ADD COLUMN played INTEGER NOT NULL DEFAULT 0;
UPDATE messages SET played = 1 WHERE from_me = 1 AND EXISTS (
    SELECT 1 FROM receipts
    WHERE chat = messages.chat AND message = messages.id AND played_at IS NOT NULL);
";

const VERSION_8: &str = "
-- the page about a chat counts these with every new message
CREATE INDEX shared_files ON messages (chat, sent_at) WHERE kind IN (1, 4, 5, 8, 12);
CREATE INDEX messages_with_links ON messages (chat, sent_at) WHERE instr(text, '://') > 0;
CREATE INDEX starred_messages ON messages (chat, sent_at) WHERE starred = 1;

-- without me
CREATE TABLE group_members (
    chat   TEXT NOT NULL,
    person TEXT NOT NULL,
    PRIMARY KEY (chat, person)
);
CREATE INDEX groups_of_a_person ON group_members (person);
";

const NEWEST: i64 = 9;

// Brings a file from an earlier build up to date, all of it or nothing.
pub fn run(connection: &mut Connection) -> Result<()> {
    let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;

    if version >= NEWEST {
        return Ok(());
    }

    let transaction = connection.transaction()?;

    if version < 1 {
        transaction.execute_batch(VERSION_1)?;
    }

    if version < 2 {
        transaction.execute_batch(VERSION_2)?;
        forget_old_view_once(&transaction)?;
    }

    if version < 3 {
        transaction.execute_batch(VERSION_3)?;
    }

    if version < 4 {
        transaction.execute_batch(VERSION_4)?;
    }

    if version < 5 {
        transaction.execute_batch(VERSION_5)?;
    }

    if version < 6 {
        transaction.execute_batch(VERSION_6)?;
    }

    if version < 7 {
        transaction.execute_batch(VERSION_7)?;
    }

    if version < 8 {
        transaction.execute_batch(VERSION_8)?;
    }

    // needs all columns
    if version < 6 {
        replace_labels(&transaction)?;
    }

    if version < 7 {
        add_waves(&transaction)?;
    }

    add_cards(&transaction)?;

    transaction.pragma_update(None, "user_version", NEWEST)?;

    transaction.commit()
}

// Earlier versions kept photos that were meant to be seen once.
fn forget_old_view_once(connection: &Connection) -> Result<()> {
    let mut statement = connection.prepare(
        "SELECT rowid, image FROM messages WHERE kind IN (0, 1) AND image IS NOT NULL",
    )?;
    let mut rows = statement.query([])?;
    let mut found = Vec::new();

    while let Some(row) = rows.next()? {
        let proto: Vec<u8> = row.get(1)?;
        let photo = wa::message::ImageMessage::decode_from_slice(&proto);

        if photo.is_ok_and(|photo| photo.view_once == Some(true)) {
            found.push(row.get(0)?);
        }
    }

    for row in found {
        forget_view_once(connection, row)?;
    }

    Ok(())
}

// earlier versions wrote "[video]" and the like, but kept the whole message
fn replace_labels(connection: &Connection) -> Result<()> {
    let mut statement = connection.prepare(
        "SELECT rowid, proto FROM messages
         WHERE proto IS NOT NULL AND kind IN (0, 9)
           AND (edited = 1 OR text LIKE '[%')",
    )?;
    let mut rows = statement.query([])?;
    let mut found = Vec::new();

    // changing them while they are read could show one twice
    while let Some(row) = rows.next()? {
        let proto: Vec<u8> = row.get(1)?;

        if let Some(file) = read_stored_file(&proto) {
            found.push((row.get(0)?, file));
        }
    }

    for (row, file) in found {
        set_file(connection, row, &file)?;
    }

    Ok(())
}

// earlier versions only showed the words of a message with a link
fn add_cards(connection: &Connection) -> Result<()> {
    let mut statement = connection.prepare(
        "SELECT rowid, proto FROM messages
         WHERE kind = 0 AND image IS NULL AND proto IS NOT NULL AND text LIKE '%.%'",
    )?;
    let mut rows = statement.query([])?;
    let mut found = Vec::new();

    while let Some(row) = rows.next()? {
        let proto: Vec<u8> = row.get(1)?;

        if let Some(card) = read_stored_card(&proto) {
            found.push((row.get::<_, i64>(0)?, card));
        }
    }

    for (row, card) in found {
        connection.execute(
            "UPDATE messages SET image = ?2, media_width = ?3, media_height = ?4 WHERE rowid = ?1",
            params![row, card.proto, card.width, card.height],
        )?;
    }

    Ok(())
}

// earlier versions kept the whole message, but only looked at its length
fn add_waves(connection: &Connection) -> Result<()> {
    let mut statement = connection.prepare(
        "SELECT rowid, image FROM messages WHERE kind = 6 AND image IS NOT NULL AND wave IS NULL",
    )?;
    let mut rows = statement.query([])?;
    let mut found = Vec::new();

    while let Some(row) = rows.next()? {
        let proto: Vec<u8> = row.get(1)?;
        let audio = wa::message::AudioMessage::decode_from_slice(&proto).ok();

        if let Some(wave) = audio.and_then(|audio| read_wave(&audio)) {
            found.push((row.get::<_, i64>(0)?, wave));
        }
    }

    for (row, wave) in found {
        connection.execute("UPDATE messages SET wave = ?2 WHERE rowid = ?1", params![row, wave])?;
    }

    Ok(())
}

// An older build can still use the file, but it stores photos without their kind.
// The index holds only such rows, so looking for them costs nothing.
pub fn repair_photos(connection: &Connection) -> Result<()> {
    connection.execute_batch(
        "CREATE INDEX IF NOT EXISTS photos_without_kind ON messages (kind)
             WHERE kind = 0 AND (image IS NOT NULL OR image_path IS NOT NULL);

         UPDATE messages SET kind = 1
             WHERE kind = 0 AND (image IS NOT NULL OR image_path IS NOT NULL);",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::SCHEMA;

    fn old_database() -> Connection {
        let connection = Connection::open_in_memory().unwrap();

        connection.execute_batch(SCHEMA).unwrap();
        connection
            .execute_batch(
                "INSERT INTO chats (id, name, unread) VALUES ('5@g.us', 'Climbing', 3);
                 INSERT INTO messages VALUES
                     ('5@g.us', 'A', '5@g.us', '1@s.whatsapp.net', 0, 'halo', 10, 2, NULL, NULL),
                     ('5@g.us', 'B', '5@g.us', '1@s.whatsapp.net', 0, '', 20, 2, x'01', NULL),
                     ('5@g.us', 'C', '5@g.us', 'me', 1, '', 30, 2, NULL, '/tmp/c.jpg'),
                     ('5@g.us', 'D', '5@g.us', '1@s.whatsapp.net', 0, '[sticker]', 40, 2, NULL, NULL);",
            )
            .unwrap();

        connection
    }

    fn read_kinds(connection: &Connection) -> Vec<(String, i64)> {
        let mut statement = connection
            .prepare("SELECT id, kind FROM messages ORDER BY id")
            .unwrap();
        let rows = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap();

        rows.collect::<Result<_>>().unwrap()
    }

    #[test]
    fn old_database_keeps_its_rows_and_learns_the_kinds() {
        let mut connection = old_database();
        let expected = [("A", 0), ("B", 1), ("C", 1), ("D", 2)].map(|(id, kind)| (id.into(), kind));

        run(&mut connection).unwrap();
        assert_eq!(read_kinds(&connection), expected);

        let chat: (String, i64, i64) = connection
            .query_row("SELECT name, unread, pinned FROM chats", [], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .unwrap();
        assert_eq!(chat, ("Climbing".into(), 3, 0));

        // a second start must leave everything alone
        let changes = connection.total_changes();
        connection.execute_batch(SCHEMA).unwrap();
        run(&mut connection).unwrap();
        assert_eq!(connection.total_changes(), changes);
        assert_eq!(read_kinds(&connection), expected);
    }

    #[test]
    fn version_1_gets_the_new_columns_and_loses_view_once_photos() {
        let file = std::env::temp_dir().join(format!("whatsup-rs-once-{}.jpg", std::process::id()));
        std::fs::write(&file, "secret").unwrap();

        let mut photo = wa::message::ImageMessage::default();
        photo.view_once = Some(true);

        let mut connection = old_database();
        connection.execute_batch(VERSION_1).unwrap();
        connection
            .pragma_update(None, "user_version", 1)
            .unwrap();
        connection
            .execute(
                "UPDATE messages SET image = ?1, image_path = ?2 WHERE id = 'B'",
                (photo.encode_to_vec(), file.to_string_lossy()),
            )
            .unwrap();
        connection.execute("DELETE FROM settings", []).unwrap();

        run(&mut connection).unwrap();

        let expected =
            [("A", 0), ("B", 10), ("C", 1), ("D", 2)].map(|(id, kind)| (id.into(), kind));
        assert_eq!(read_kinds(&connection), expected);
        assert!(!file.exists());

        let is_empty: bool = connection
            .query_row(
                "SELECT image IS NULL AND image_path IS NULL AND proto IS NULL
                 FROM messages WHERE id = 'B'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(is_empty);

        let resync: String = connection
            .query_row("SELECT value FROM settings", [], |row| row.get(0))
            .unwrap();
        assert_eq!(resync, "1");

        let changes = connection.total_changes();
        run(&mut connection).unwrap();
        assert_eq!(connection.total_changes(), changes);
    }

    #[test]
    fn version_2_only_gets_what_is_new() {
        let mut connection = old_database();
        connection.execute_batch(VERSION_1).unwrap();
        connection.execute_batch(VERSION_2).unwrap();
        connection
            .pragma_update(None, "user_version", 2)
            .unwrap();
        connection.execute("DELETE FROM settings", []).unwrap();
        let kinds = read_kinds(&connection);

        run(&mut connection).unwrap();

        assert_eq!(read_kinds(&connection), kinds);
        assert!(connection.prepare("SELECT emptied_at FROM chats").is_ok());
        assert!(connection.prepare("SELECT tries FROM history_parts").is_ok());

        // the pins are loaded by now, they must not be asked for again
        let setting_count: i64 = connection
            .query_row("SELECT COUNT(*) FROM settings", [], |row| row.get(0))
            .unwrap();
        assert_eq!(setting_count, 0);
    }

    #[test]
    fn labels_from_before_become_files() {
        let mut document = wa::message::DocumentMessage::default();
        document.file_name = Some("Plan.pdf".into());
        document.file_length = Some(2048);
        document.media_key = Some(vec![7; 32]);

        let mut message = wa::Message::default();
        message.document_message = whatsapp_rust::prelude::MessageField::some(document);

        let mut connection = old_database();

        for version in [VERSION_1, VERSION_2, VERSION_3, VERSION_4, VERSION_5] {
            connection.execute_batch(version).unwrap();
        }

        connection.pragma_update(None, "user_version", 5).unwrap();
        connection
            .execute(
                "UPDATE messages SET kind = 0, text = '[document: Plan.pdf]', proto = ?1
                 WHERE rowid = (SELECT MIN(rowid) FROM messages)",
                [message.encode_to_vec()],
            )
            .unwrap();

        run(&mut connection).unwrap();

        let row: (i64, String, String, i64, bool) = connection
            .query_row(
                "SELECT kind, text, file_name, file_size, image IS NOT NULL FROM messages
                 ORDER BY rowid LIMIT 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
            )
            .unwrap();
        assert_eq!(row, (8, String::new(), "Plan.pdf".into(), 2048, true));
    }

    #[test]
    fn an_old_voice_message_gets_its_wave() {
        let mut audio = wa::message::AudioMessage::default();
        audio.waveform = Some(vec![0, 50, 255]);

        let mut connection = old_database();
        let versions = [VERSION_1, VERSION_2, VERSION_3, VERSION_4, VERSION_5, VERSION_6];

        for version in versions {
            connection.execute_batch(version).unwrap();
        }

        connection.pragma_update(None, "user_version", 6).unwrap();
        connection
            .execute(
                "UPDATE messages SET kind = 6, image = ?1 WHERE id = 'B'",
                [audio.encode_to_vec()],
            )
            .unwrap();

        run(&mut connection).unwrap();

        let wave: Vec<u8> = connection
            .query_row("SELECT wave FROM messages WHERE id = 'B'", [], |row| row.get(0))
            .unwrap();
        assert_eq!(wave, [0, 50, 100]);
    }

    #[test]
    fn version_7_learns_to_find_what_was_shared() {
        let mut connection = old_database();
        let versions = [VERSION_1, VERSION_2, VERSION_3, VERSION_4, VERSION_5, VERSION_6, VERSION_7];

        for version in versions {
            connection.execute_batch(version).unwrap();
        }

        connection.pragma_update(None, "user_version", 7).unwrap();
        let kinds = read_kinds(&connection);

        run(&mut connection).unwrap();

        assert_eq!(read_kinds(&connection), kinds);
        assert!(connection.prepare("SELECT person FROM group_members").is_ok());
    }

    #[test]
    fn version_8_learns_what_is_behind_a_link() {
        let mut connection = old_database();
        let versions = [VERSION_1, VERSION_2, VERSION_3, VERSION_4, VERSION_5, VERSION_6, VERSION_7, VERSION_8];

        for version in versions {
            connection.execute_batch(version).unwrap();
        }

        let mut link = wa::message::ExtendedTextMessage::default();
        link.text = Some("https://example.com".into());
        link.title = Some("Example".into());

        let mut message = wa::Message::default();
        message.extended_text_message = whatsapp_rust::prelude::MessageField::some(link);

        connection.pragma_update(None, "user_version", 8).unwrap();
        connection
            .execute(
                "UPDATE messages SET proto = ?1, kind = 0, image = NULL, text = 'https://example.com'
                 WHERE id = 'A'",
                [message.encode_to_vec()],
            )
            .unwrap();

        run(&mut connection).unwrap();

        let card: Vec<u8> = connection
            .query_row("SELECT image FROM messages WHERE id = 'A'", [], |row| row.get(0))
            .unwrap();

        assert_eq!(crate::whatsapp::read_card(&card).unwrap().title, "Example");
    }

    #[test]
    fn an_old_unsent_message_gets_a_real_id_and_waits_for_the_user() {
        let mut connection = old_database();

        for version in [VERSION_1, VERSION_2, VERSION_3] {
            connection.execute_batch(version).unwrap();
        }

        connection.pragma_update(None, "user_version", 3).unwrap();
        connection
            .execute_batch(
                "UPDATE messages SET id = 'local-1-0', status = 1 WHERE id = 'A';
                 UPDATE messages SET id = 'local-2-0', status = 0 WHERE id = 'C';",
            )
            .unwrap();

        run(&mut connection).unwrap();

        let mut statement = connection
            .prepare("SELECT DISTINCT id FROM messages WHERE status = 0")
            .unwrap();
        let ids: Vec<String> = statement
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_>>()
            .unwrap();

        assert_eq!(ids.len(), 2);
        assert!(ids.iter().all(|id| id.starts_with("3EB0") && id.len() == 22));
    }

    #[test]
    fn photos_from_an_older_build_are_repaired() {
        let mut connection = old_database();
        run(&mut connection).unwrap();
        repair_photos(&connection).unwrap();

        // what the older build writes, it does not know the new columns
        connection
            .execute_batch(
                "INSERT INTO messages
                     (chat, id, address, sender, from_me, text, sent_at, status, image)
                 VALUES ('5@g.us', 'E', '5@g.us', '1@s.whatsapp.net', 0, '', 50, 2, x'01');",
            )
            .unwrap();
        repair_photos(&connection).unwrap();

        let expected =
            [("A", 0), ("B", 1), ("C", 1), ("D", 2), ("E", 1)].map(|(id, kind)| (id.into(), kind));
        assert_eq!(read_kinds(&connection), expected);

        let plan: String = connection
            .query_row(
                "EXPLAIN QUERY PLAN UPDATE messages SET kind = 1
                 WHERE kind = 0 AND (image IS NOT NULL OR image_path IS NOT NULL)",
                [],
                |row| row.get(3),
            )
            .unwrap();
        assert!(plan.contains("photos_without_kind"), "{plan}");
    }

    #[test]
    fn failed_migration_changes_nothing() {
        let mut connection = old_database();
        connection
            .execute_batch("CREATE TABLE settings (name TEXT);")
            .unwrap();

        assert!(run(&mut connection).is_err());

        let version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 0);
        assert!(connection.prepare("SELECT kind FROM messages").is_err());
    }
}
