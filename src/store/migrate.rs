use rusqlite::{Connection, Result};

/// Only adds things, so an older build can still open the file.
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

/// Brings a file from an earlier build up to date, all of it or nothing.
pub fn run(connection: &mut Connection) -> Result<()> {
    let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;

    if version >= 1 {
        return Ok(());
    }

    let transaction = connection.transaction()?;

    transaction.execute_batch(VERSION_1)?;
    transaction.pragma_update(None, "user_version", 1)?;

    transaction.commit()
}

/// An older build can still use the file, but it stores photos without their kind.
/// The index holds only such rows, so looking for them costs nothing.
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
