use rusqlite::{Connection, OptionalExtension, Result, params};

use super::Store;
use super::contacts::{choose_name, resolve_id};
use super::messages::{Kind, ME, Status};

// the clocks of two devices, when both write down the same call
const SAME_CALL_SECONDS: i64 = 5;
const MOST_CALLS: u32 = 500;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum CallOutcome {
    Answered,
    // nobody took it, also one of mine
    #[default]
    Missed,
    Declined,
}

// what one of the sources knows about a call
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NewCall {
    pub id: String,
    // none when nobody can tell who it was with
    pub chat: Option<String>,
    // none when the source does not say it
    pub from_me: Option<bool>,
    pub is_video: bool,
    pub started_at: i64,
    pub seconds: Option<u32>,
    pub outcome: CallOutcome,
    // another device of mine took it
    pub is_elsewhere: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub id: String,
    pub chat: String,
    pub name: String,
    pub from_me: Option<bool>,
    pub is_video: bool,
    pub started_at: i64,
    pub outcome: CallOutcome,
    pub seconds: Option<u32>,
    pub is_elsewhere: bool,
}

impl Call {
    // i did not take it
    pub fn is_missed(&self) -> bool {
        self.outcome == CallOutcome::Missed && self.from_me != Some(true)
    }
}

impl CallOutcome {
    fn to_number(self) -> i64 {
        match self {
            CallOutcome::Answered => 0,
            CallOutcome::Missed => 1,
            CallOutcome::Declined => 2,
        }
    }

    fn from_number(number: i64) -> Self {
        match number {
            0 => CallOutcome::Answered,
            2 => CallOutcome::Declined,
            _ => CallOutcome::Missed,
        }
    }

    // the text of its line in the chat, shown_call reads it again
    pub fn describe(self, is_video: bool) -> &'static str {
        match (self, is_video) {
            (CallOutcome::Answered, false) => "Voice call",
            (CallOutcome::Answered, true) => "Video call",
            (CallOutcome::Missed, false) => "Missed voice call",
            (CallOutcome::Missed, true) => "Missed video call",
            (CallOutcome::Declined, false) => "Declined voice call",
            (CallOutcome::Declined, true) => "Declined video call",
        }
    }
}

impl Store {
    // it happens now, so the chat gets a line and a missed one is new
    pub fn add_live_call(&self, call: &NewCall) -> Result<()> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;

        write_call(&transaction, call, &[], true)?;
        write_line(&transaction, &call.id)?;

        transaction.commit()
    }

    // from the history, whose chats have their lines already
    pub fn add_old_call(&self, call: &NewCall, proto: &[u8]) -> Result<()> {
        write_call(&self.lock(), call, proto, false)
    }

    // someone rang, but another source can know better how it went on
    pub fn add_missed_call(&self, call: &NewCall) -> Result<()> {
        let is_known = self
            .lock()
            .prepare_cached("SELECT 1 FROM calls WHERE id = ?1")?
            .exists([&call.id])?;

        if is_known {
            return Ok(());
        }

        self.add_live_call(call)
    }

    // the newest first
    pub fn calls(&self) -> Result<Vec<Call>> {
        let connection = self.lock();
        let mut statement = connection.prepare_cached(
            "SELECT k.id, k.chat, c.name, p.full_name, p.push_name, k.from_me, k.is_video,
                    k.started_at, k.outcome, k.seconds, k.is_elsewhere
             FROM calls k
             LEFT JOIN chats c ON c.id = k.chat
             LEFT JOIN contacts p ON p.id = k.chat
             WHERE k.chat IS NOT NULL AND k.is_hidden = 0
             ORDER BY k.started_at DESC, k.rowid DESC
             LIMIT ?1",
        )?;
        let calls = statement.query_map([MOST_CALLS], |row| {
            let chat: String = row.get(1)?;

            Ok(Call {
                id: row.get(0)?,
                name: choose_name(&chat, row.get(2)?, row.get(3)?, row.get(4)?),
                chat,
                from_me: row.get(5)?,
                is_video: row.get(6)?,
                started_at: row.get(7)?,
                outcome: CallOutcome::from_number(row.get(8)?),
                seconds: row.get(9)?,
                is_elsewhere: row.get(10)?,
            })
        })?;

        calls.collect()
    }

    // missed since the page with the calls was open
    pub fn new_missed_calls(&self) -> Result<u32> {
        self.lock()
            .prepare_cached(
                "SELECT COUNT(*) FROM calls
                 WHERE is_seen = 0 AND outcome = 1 AND from_me IS NOT 1 AND chat IS NOT NULL
                   AND is_hidden = 0",
            )?
            .query_row([], |row| row.get(0))
    }

    pub fn see_calls(&self) -> Result<()> {
        self.lock().execute("UPDATE calls SET is_seen = 1 WHERE is_seen = 0", [])?;

        Ok(())
    }

    // only here, their lines in the chats stay
    pub fn delete_calls(&self, ids: &[String]) -> Result<()> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;

        for id in ids {
            transaction.execute("UPDATE calls SET is_hidden = 1 WHERE id = ?1", [id])?;
        }

        transaction.commit()
    }

    pub fn clear_calls(&self) -> Result<()> {
        self.lock().execute("UPDATE calls SET is_hidden = 1", [])?;

        Ok(())
    }
}

// one row for a call, however many sources tell about it. an answered one stays answered
pub fn write_call(connection: &Connection, call: &NewCall, proto: &[u8], is_new: bool) -> Result<()> {
    let chat = call.chat.as_deref().map(|chat| resolve_id(connection, chat)).transpose()?;

    connection.execute(
        "INSERT INTO calls (id, started_at, proto, chat, from_me, is_video, outcome, seconds, is_seen,
                            is_elsewhere)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT (id) DO UPDATE SET
             proto = CASE WHEN length(excluded.proto) > 0 THEN excluded.proto ELSE proto END,
             chat = COALESCE(chat, excluded.chat),
             from_me = COALESCE(excluded.from_me, from_me),
             is_video = MAX(is_video, excluded.is_video),
             outcome = CASE WHEN outcome = 0 THEN 0 ELSE excluded.outcome END,
             -- a length of my own means that i talked here, the phone calls that elsewhere
             is_elsewhere = CASE WHEN outcome = 0 AND seconds > 0 THEN is_elsewhere
                                 ELSE MAX(is_elsewhere, excluded.is_elsewhere) END,
             seconds = COALESCE(excluded.seconds, seconds)",
        params![
            call.id,
            call.started_at,
            proto,
            chat,
            call.from_me,
            call.is_video,
            call.outcome.to_number(),
            call.seconds,
            !is_new,
            call.is_elsewhere,
        ],
    )?;

    Ok(())
}

// the phone does not send one for calls that other devices know about
fn write_line(connection: &Connection, id: &str) -> Result<()> {
    let known = connection
        .prepare_cached(
            "SELECT chat, from_me, is_video, started_at, outcome, seconds FROM calls
             WHERE id = ?1 AND chat IS NOT NULL",
        )?
        .query_row([id], |row| {
            let chat: String = row.get(0)?;
            let from_me: Option<bool> = row.get(1)?;
            let is_video: bool = row.get(2)?;
            let started_at: i64 = row.get(3)?;
            let outcome = CallOutcome::from_number(row.get(4)?);
            let seconds: Option<u32> = row.get(5)?;

            Ok((chat, from_me.unwrap_or(false), outcome.describe(is_video), started_at, seconds))
        })
        .optional()?;

    let Some((chat, from_me, words, started_at, seconds)) = known else {
        return Ok(());
    };

    let changed = connection.execute(
        "UPDATE messages SET text = ?3, seconds = ?4, from_me = ?5
         WHERE chat = ?1 AND id = ?2 AND kind = ?6",
        params![chat, id, words, seconds, from_me, Kind::Call.to_number()],
    )?;

    if changed > 0 || has_other_line(connection, &chat, id, started_at)? {
        return Ok(());
    }

    let sender = if from_me { ME } else { &chat };

    connection.execute(
        "INSERT OR IGNORE INTO messages (chat, id, address, sender, from_me, text, sent_at, status, kind, seconds)
         VALUES (?1, ?2, ?1, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            chat,
            id,
            sender,
            from_me,
            words,
            started_at,
            Status::Sent.to_number(),
            Kind::Call.to_number(),
            seconds,
        ],
    )?;

    Ok(())
}

// the same call under another id
pub fn has_other_line(connection: &Connection, chat: &str, id: &str, at: i64) -> Result<bool> {
    connection
        .prepare_cached(
            "SELECT 1 FROM messages
             WHERE chat = ?1 AND id <> ?2 AND kind = ?3 AND sent_at BETWEEN ?4 AND ?5",
        )?
        .exists(params![
            chat,
            id,
            Kind::Call.to_number(),
            at - SAME_CALL_SECONDS,
            at + SAME_CALL_SECONDS,
        ])
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    const FRIEND: &str = "1@s.whatsapp.net";

    fn call(id: &str, outcome: CallOutcome) -> NewCall {
        NewCall {
            id: id.into(),
            chat: Some(FRIEND.into()),
            from_me: Some(false),
            started_at: 100,
            outcome,
            ..NewCall::default()
        }
    }

    #[test]
    fn a_call_from_several_sources_is_one_call() {
        let store = Store::open(Path::new(":memory:")).unwrap();
        let answered = NewCall { seconds: Some(70), ..call("A", CallOutcome::Answered) };

        store.add_live_call(&answered).unwrap();
        store.add_missed_call(&call("A", CallOutcome::Missed)).unwrap();
        store.add_old_call(&NewCall { from_me: None, ..call("A", CallOutcome::Missed) }, &[1]).unwrap();

        let calls = store.calls().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!((calls[0].outcome, calls[0].from_me), (CallOutcome::Answered, Some(false)));

        let lines = store.messages(FRIEND, 9, None).unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!((lines[0].kind, lines[0].facts.seconds), (Kind::Call, Some(70)));
        assert_eq!(lines[0].text, "Voice call");
    }

    #[test]
    fn a_missed_call_can_turn_out_to_be_answered_elsewhere() {
        let store = Store::open(Path::new(":memory:")).unwrap();

        store.add_missed_call(&call("A", CallOutcome::Missed)).unwrap();
        assert_eq!(store.new_missed_calls().unwrap(), 1);

        store.add_live_call(&call("A", CallOutcome::Answered)).unwrap();
        assert_eq!(store.new_missed_calls().unwrap(), 0);
        assert_eq!(store.messages(FRIEND, 9, None).unwrap()[0].text, "Voice call");
    }

    #[test]
    fn only_new_missed_calls_are_counted() {
        let store = Store::open(Path::new(":memory:")).unwrap();

        store.add_old_call(&call("old", CallOutcome::Missed), &[1]).unwrap();
        store.add_live_call(&NewCall { from_me: Some(true), ..call("mine", CallOutcome::Missed) }).unwrap();
        assert_eq!(store.new_missed_calls().unwrap(), 0);

        store.add_missed_call(&NewCall { started_at: 200, ..call("new", CallOutcome::Missed) }).unwrap();
        assert_eq!(store.new_missed_calls().unwrap(), 1);

        store.see_calls().unwrap();
        store.add_missed_call(&NewCall { started_at: 200, ..call("new", CallOutcome::Missed) }).unwrap();
        assert_eq!(store.new_missed_calls().unwrap(), 0);
    }

    #[test]
    fn the_line_of_the_phone_is_not_repeated() {
        let store = Store::open(Path::new(":memory:")).unwrap();
        let line = crate::store::NewMessage {
            chat: FRIEND.into(),
            id: "other id".into(),
            sender: FRIEND.into(),
            text: CallOutcome::Missed.describe(false).into(),
            kind: Kind::Call,
            sent_at: 102,
            ..Default::default()
        };

        store.add_message(&line).unwrap();
        store.add_missed_call(&call("A", CallOutcome::Missed)).unwrap();
        assert_eq!(store.messages(FRIEND, 9, None).unwrap().len(), 1);

        // the other way round
        store.add_missed_call(&NewCall { started_at: 500, ..call("B", CallOutcome::Missed) }).unwrap();
        let line = crate::store::NewMessage { id: "third".into(), sent_at: 499, ..line };
        assert!(!store.add_message(&line).unwrap());
        assert_eq!(store.messages(FRIEND, 9, None).unwrap().len(), 2);

        // nothing the phone could be asked about
        assert!(store.oldest_message(FRIEND).unwrap().is_none());
        assert!(store.newest_known(FRIEND).unwrap().is_none());
    }

    #[test]
    fn a_deleted_call_does_not_come_back() {
        let store = Store::open(Path::new(":memory:")).unwrap();
        store.add_missed_call(&call("A", CallOutcome::Missed)).unwrap();
        store.add_missed_call(&NewCall { started_at: 200, ..call("B", CallOutcome::Missed) }).unwrap();

        store.delete_calls(&["A".into()]).unwrap();
        assert_eq!(store.calls().unwrap().len(), 1);
        assert_eq!(store.new_missed_calls().unwrap(), 1);

        store.clear_calls().unwrap();
        store.add_old_call(&call("A", CallOutcome::Missed), &[1]).unwrap();
        store.add_live_call(&call("B", CallOutcome::Answered)).unwrap();
        assert!(store.calls().unwrap().is_empty());
        assert_eq!(store.messages(FRIEND, 9, None).unwrap().len(), 2);
    }

    #[test]
    fn a_call_i_took_here_was_not_taken_elsewhere() {
        let store = Store::open(Path::new(":memory:")).unwrap();
        let elsewhere = |id| NewCall { is_elsewhere: true, ..call(id, CallOutcome::Answered) };

        store.add_live_call(&NewCall { seconds: Some(9), ..call("here", CallOutcome::Answered) }).unwrap();
        store.add_live_call(&elsewhere("here")).unwrap();
        store.add_missed_call(&NewCall { started_at: 50, ..call("there", CallOutcome::Missed) }).unwrap();
        store.add_live_call(&elsewhere("there")).unwrap();

        let known: Vec<bool> = store.calls().unwrap().iter().map(|call| call.is_elsewhere).collect();
        assert_eq!(known, [false, true]);
    }

    #[test]
    fn calls_follow_someone_to_the_phone_number() {
        let store = Store::open(Path::new(":memory:")).unwrap();
        store.add_missed_call(&NewCall { chat: Some("7@lid".into()), ..call("A", CallOutcome::Missed) }).unwrap();
        store.link_ids("7@lid", FRIEND).unwrap();

        assert_eq!(store.calls().unwrap()[0].chat, FRIEND);
    }
}
