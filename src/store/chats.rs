use rusqlite::{OptionalExtension, Result, params};

use super::Store;
use super::contacts::{choose_name, resolve_id};
use super::mentions::name_mentions;
use super::messages::{DELETED, Kind, Status, read_mentions};

#[derive(Debug, Clone)]
pub struct Chat {
    pub id: String,
    pub name: String,
    pub unread: u32,
    // none when all messages are gone
    pub last: Option<LastMessage>,
    // unix seconds, still there when the message is not
    pub last_at: i64,
    // unix seconds, 0 means not muted
    pub muted_until: i64,
    pub is_pinned: bool,
    pub is_archived: bool,
    // by hand, without an unread message
    pub is_marked_unread: bool,
    // unread messages that name me or answer me
    pub mentions: u32,
    // a group that i am no longer in
    pub has_left: bool,
    pub is_favorite: bool,
}

#[derive(Debug, Clone)]
pub struct LastMessage {
    pub text: String,
    pub kind: Kind,
    pub from_me: bool,
    pub status: Status,
    pub sender_name: String,
}

impl Chat {
    pub fn is_group(&self) -> bool {
        self.id.ends_with("@g.us")
    }

    pub fn is_unread(&self) -> bool {
        self.unread > 0 || self.is_marked_unread
    }
}

impl LastMessage {
    pub fn is_deleted(&self) -> bool {
        self.kind == Kind::Text && self.text == DELETED
    }
}

impl Store {
    pub fn knows_chat(&self, id: &str) -> Result<bool> {
        let connection = self.lock();
        let id = resolve_id(&connection, id)?;

        connection.query_row("SELECT EXISTS (SELECT 1 FROM chats WHERE id = ?1)", [id], |row| {
            row.get(0)
        })
    }

    // every chat that has or had a message, pinned ones and then the newest first
    pub fn chats(&self) -> Result<Vec<Chat>> {
        let connection = self.lock();

        let mut statement = connection.prepare_cached(
            "SELECT known.chat, c.name, p.full_name, p.push_name, COALESCE(c.unread, 0),
                    COALESCE(NULLIF(m.text, ''), m.file_name, m.text), m.from_me, COALESCE(m.sent_at, c.emptied_at) AS last_at,
                    m.kind, m.status,
                    COALESCE(l.phone, m.sender), s.full_name, s.push_name,
                    COALESCE(c.muted_until, 0), COALESCE(c.pinned, 0) > 0,
                    COALESCE(c.archived, 0), COALESCE(c.marked_unread, 0),
                    COALESCE(c.mentions, 0), COALESCE(c.has_left, 0),
                    CASE WHEN instr(m.text, '@') THEN m.proto END, m.edited,
                    known.chat IN (SELECT COALESCE(l.phone, f.id) FROM favorites f
                                   LEFT JOIN id_links l ON l.lid = f.id)
             FROM (SELECT chat FROM messages
                   UNION SELECT id FROM chats WHERE emptied_at > 0) known
             LEFT JOIN messages m ON m.rowid = (
                 SELECT rowid FROM messages WHERE chat = known.chat AND hidden = 0
                 ORDER BY sent_at DESC, rowid DESC LIMIT 1)
             LEFT JOIN chats c ON c.id = known.chat
             LEFT JOIN contacts p ON p.id = known.chat
             LEFT JOIN id_links l ON l.lid = m.sender
             LEFT JOIN contacts s ON s.id = COALESCE(l.phone, m.sender)
             ORDER BY COALESCE(c.pinned, 0) DESC, last_at DESC, m.rowid DESC",
        )?;

        let rows = statement.query_map([], |row| {
            let id: String = row.get(0)?;
            let name = choose_name(&id, row.get(1)?, row.get(2)?, row.get(3)?);
            let sender: Option<String> = row.get(10)?;

            let last = match sender {
                Some(sender) => Some(LastMessage {
                    text: {
                        let text: String = row.get(5)?;
                        let mentioned = read_mentions(row, 19)?;

                        name_mentions(&connection, &text, mentioned.as_ref(), row.get(20)?)?.text
                    },
                    from_me: row.get(6)?,
                    kind: Kind::from_number(row.get(8)?),
                    status: Status::from_number(row.get(9)?),
                    sender_name: choose_name(&sender, None, row.get(11)?, row.get(12)?),
                }),
                None => None,
            };

            Ok(Chat {
                id,
                name,
                unread: row.get(4)?,
                last,
                last_at: row.get(7)?,
                muted_until: row.get(13)?,
                is_pinned: row.get(14)?,
                is_archived: row.get(15)?,
                is_marked_unread: row.get(16)?,
                mentions: row.get(17)?,
                has_left: row.get(18)?,
                is_favorite: row.get(21)?,
            })
        })?;

        rows.collect()
    }

    // one that i just created, nobody has written in it
    pub fn add_empty_chat(&self, id: &str, name: &str, created_at: i64) -> Result<()> {
        self.set_chat_name(id, name)?;
        self.lock().execute(
            "UPDATE chats SET emptied_at = MAX(emptied_at, ?2) WHERE id = ?1",
            params![id, created_at],
        )?;

        Ok(())
    }

    pub fn set_chat_name(&self, id: &str, name: &str) -> Result<()> {
        let connection = self.lock();
        let id = resolve_id(&connection, id)?;

        connection.execute(
            "INSERT INTO chats (id, name) VALUES (?1, ?2)
             ON CONFLICT (id) DO UPDATE SET name = ?2",
            params![id, name],
        )?;

        Ok(())
    }

    // Reading the chat also takes back what was marked by hand.
    pub fn set_unread(&self, id: &str, unread: u32) -> Result<()> {
        let connection = self.lock();
        let id = resolve_id(&connection, id)?;

        connection.execute(
            "INSERT INTO chats (id, unread) VALUES (?1, ?2)
             ON CONFLICT (id) DO UPDATE SET unread = ?2, marked_unread = 0,
                 mentions = MIN(mentions, ?2)",
            params![id, unread],
        )?;

        Ok(())
    }

    // new ones can have arrived since they were taken away
    pub fn restore_unread(&self, id: &str, count: u32) -> Result<()> {
        let connection = self.lock();
        let id = resolve_id(&connection, id)?;

        connection.execute(
            "UPDATE chats SET unread = unread + ?2 WHERE id = ?1",
            params![id, count],
        )?;

        Ok(())
    }

    pub fn add_unread(&self, id: &str, mentions_me: bool) -> Result<()> {
        let connection = self.lock();
        let id = resolve_id(&connection, id)?;

        connection.execute(
            "INSERT INTO chats (id, unread, mentions) VALUES (?1, 1, ?2)
             ON CONFLICT (id) DO UPDATE SET unread = unread + 1, mentions = mentions + ?2",
            params![id, mentions_me],
        )?;

        Ok(())
    }

    // Unix seconds. 0 means not muted, i64::MAX means forever.
    pub fn set_muted_until(&self, id: &str, muted_until: i64) -> Result<()> {
        self.set_chat_value(id, "muted_until", muted_until)
    }

    // Unix seconds of the pin, 0 takes it away.
    pub fn set_pinned(&self, id: &str, pinned_at: i64) -> Result<()> {
        self.set_chat_value(id, "pinned", pinned_at)
    }

    pub fn set_archived(&self, id: &str, is_archived: bool) -> Result<()> {
        self.set_chat_value(id, "archived", is_archived.into())
    }

    pub fn set_marked_unread(&self, id: &str, is_marked: bool) -> Result<()> {
        self.set_chat_value(id, "marked_unread", is_marked.into())
    }

    pub fn set_left(&self, id: &str, has_left: bool) -> Result<()> {
        self.set_chat_value(id, "has_left", has_left.into())
    }

    // every group that is not among these was left
    pub fn set_current_groups(&self, ids: &[String]) -> Result<()> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;

        transaction.execute("UPDATE chats SET has_left = 1 WHERE id LIKE '%@g.us'", [])?;

        for id in ids {
            transaction.execute("UPDATE chats SET has_left = 0 WHERE id = ?1", [id])?;
        }

        transaction.commit()
    }

    pub fn set_mentions(&self, id: &str, mentions: u32) -> Result<()> {
        self.set_chat_value(id, "mentions", mentions.into())
    }

    fn set_chat_value(&self, id: &str, column: &str, value: i64) -> Result<()> {
        let connection = self.lock();
        let id = resolve_id(&connection, id)?;

        connection.execute(
            &format!(
                "INSERT INTO chats (id, {column}) VALUES (?1, ?2)
                 ON CONFLICT (id) DO UPDATE SET {column} = ?2"
            ),
            params![id, value],
        )?;

        Ok(())
    }

    // how long new messages stay, in seconds, 0 for ever. set_at is when that was chosen, 0 when
    // nobody knows. history arrives in any order and must not bring an old choice back
    pub fn set_timer(&self, id: &str, seconds: u32, set_at: i64) -> Result<()> {
        let connection = self.lock();
        let id = resolve_id(&connection, id)?;

        connection.execute(
            "INSERT INTO chats (id, timer, timer_set_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (id) DO UPDATE SET timer = ?2, timer_set_at = ?3
             WHERE timer_set_at <= ?3",
            // 0 in the file means that the timer was never learned
            params![id, seconds, set_at.max(1)],
        )?;

        Ok(())
    }

    // how many people besides me are in a group
    pub fn set_other_members(&self, id: &str, count: usize) -> Result<()> {
        self.set_chat_value(id, "other_members", i64::try_from(count).unwrap_or(0))
    }

    // in seconds, 0 when messages stay, none when it is not known yet
    pub fn timer(&self, id: &str) -> Result<Option<u32>> {
        let connection = self.lock();
        let id = resolve_id(&connection, id)?;

        connection
            .query_row(
                "SELECT timer FROM chats WHERE id = ?1 AND (timer > 0 OR timer_set_at > 0)",
                [id],
                |row| row.get(0),
            )
            .optional()
    }

    pub fn is_muted(&self, id: &str, now: i64) -> Result<bool> {
        let connection = self.lock();
        let id = resolve_id(&connection, id)?;

        let muted_until: Option<i64> = connection
            .query_row("SELECT muted_until FROM chats WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()?;

        Ok(muted_until.unwrap_or(0) > now)
    }

    pub fn chat_name(&self, id: &str) -> Result<String> {
        let chat_name: Option<String> = {
            let connection = self.lock();
            let id = resolve_id(&connection, id)?;

            connection
                .query_row("SELECT name FROM chats WHERE id = ?1", [id], |row| {
                    row.get(0)
                })
                .optional()?
                .flatten()
        };

        // a group has no contact entry, a person's saved name wins over the chat name
        if id.ends_with("@g.us") {
            return Ok(chat_name.unwrap_or_else(|| "Unnamed group".to_string()));
        }

        self.display_name(id)
    }
}
