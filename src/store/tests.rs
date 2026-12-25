use super::*;

fn open_empty() -> Store {
    Store::open(Path::new(":memory:")).expect("failed to open test store")
}

fn message(chat: &str, id: &str, sent_at: i64) -> NewMessage {
    NewMessage {
        chat: chat.into(),
        id: id.into(),
        sender: chat.into(),
        from_me: false,
        text: format!("text of {id}"),
        sent_at,
        ..NewMessage::default()
    }
}

#[test]
fn same_message_is_only_stored_once() {
    let store = open_empty();
    let hello = message("1@s.whatsapp.net", "A", 10);

    assert!(store.add_message(&hello).unwrap());
    assert!(!store.add_message(&hello).unwrap());
    assert_eq!(store.messages("1@s.whatsapp.net", 50, None).unwrap().len(), 1);
}

#[test]
fn linking_ids_merges_both_chats() {
    let store = open_empty();
    store.add_message(&message("9@lid", "A", 10)).unwrap();
    store.add_unread("9@lid", false).unwrap();
    store
        .add_message(&message("1@s.whatsapp.net", "B", 20))
        .unwrap();
    store.set_full_name("9@lid", "Budi").unwrap();

    store.link_ids("9@lid", "1@s.whatsapp.net").unwrap();
    store.add_message(&message("9@lid", "C", 30)).unwrap();

    let chats = store.chats().unwrap();
    assert_eq!(chats.len(), 1);
    assert_eq!(chats[0].id, "1@s.whatsapp.net");
    assert_eq!(chats[0].name, "Budi");
    assert_eq!(chats[0].unread, 1);
    let last = chats[0].last.as_ref().expect("the chat has messages");
    assert_eq!(last.text, "text of C");
    assert_eq!(store.messages("1@s.whatsapp.net", 50, None).unwrap().len(), 3);
}

#[test]
fn chat_list_shows_the_last_message() {
    let store = open_empty();
    let group = "5@g.us";
    let mut first = message(group, "A", 10);
    first.sender = "9@lid".into();
    store.add_message(&first).unwrap();

    // two in the same second, the one that came later counts
    let mut second = message(group, "B", 10);
    second.sender = "9@lid".into();
    store.add_message(&second).unwrap();

    store.link_ids("9@lid", "1@s.whatsapp.net").unwrap();
    store.set_full_name("1@s.whatsapp.net", "Budi").unwrap();
    store.set_muted_until(group, i64::MAX).unwrap();

    let chat = &store.chats().unwrap()[0];
    let last = chat.last.as_ref().expect("the chat has messages");
    assert_eq!(last.text, "text of B");
    assert_eq!(last.sender_name, "Budi");
    assert_eq!(last.status, Status::Sent);
    assert_eq!(chat.muted_until, i64::MAX);
}

#[test]
fn status_never_goes_backwards() {
    let store = open_empty();
    let mut mine = message("1@s.whatsapp.net", "A", 10);
    mine.from_me = true;
    store.add_message(&mine).unwrap();

    store
        .raise_status("1@s.whatsapp.net", "A", Status::Read)
        .unwrap();
    store
        .raise_status("1@s.whatsapp.net", "A", Status::Delivered)
        .unwrap();

    let messages = store.messages("1@s.whatsapp.net", 50, None).unwrap();
    assert_eq!(messages[0].status, Status::Read);
}

#[test]
fn only_the_author_can_change_a_message() {
    let store = open_empty();
    let group = "5@g.us";
    let mut original = message(group, "A", 10);
    original.sender = "1@s.whatsapp.net".into();
    store.add_message(&original).unwrap();

    store
        .edit_message(group, "A", "2@s.whatsapp.net", false, "fake")
        .unwrap();
    assert_eq!(store.messages(group, 50, None).unwrap()[0].text, "text of A");

    store
        .edit_message(group, "A", "1@s.whatsapp.net", false, "real")
        .unwrap();
    assert_eq!(store.messages(group, 50, None).unwrap()[0].text, "real");
}

#[test]
fn failed_sends_are_marked_after_a_restart() {
    let store = open_empty();
    let mut mine = message("1@s.whatsapp.net", "local-1", 10);
    mine.from_me = true;
    mine.status = Status::Sending;
    store.add_message(&mine).unwrap();

    store.fail_unfinished_sends().unwrap();

    let messages = store.messages("1@s.whatsapp.net", 50, None).unwrap();
    assert_eq!(messages[0].status, Status::Failed);
}

#[test]
fn old_sticker_gets_its_keys_when_it_comes_again() {
    let store = open_empty();
    let mut sticker = message("1@s.whatsapp.net", "A", 10);
    sticker.text = "[sticker]".into();
    sticker.kind = Kind::Sticker;
    sticker.media = Some(Media {
        proto: None,
        width: None,
        height: None,
    });
    store.add_message(&sticker).unwrap();

    sticker.text = String::new();
    sticker.kind = Kind::Sticker;
    sticker.media = Some(Media {
        proto: Some(vec![1, 2]),
        width: Some(512),
        height: Some(512),
    });

    // not new, so it is neither unread nor worth a notification
    assert!(!store.add_message(&sticker).unwrap());

    let stored = &store.messages("1@s.whatsapp.net", 50, None).unwrap()[0];
    assert!(stored.has_media);
    assert_eq!(stored.kind, Kind::Sticker);
    assert_eq!(stored.media_size, Some((512, 512)));
    assert_eq!(stored.text, "");
}

#[test]
fn a_sticker_cannot_replace_someone_elses_message() {
    let store = open_empty();
    let mut old = message("5@g.us", "A", 10);
    old.sender = "1@s.whatsapp.net".into();
    old.kind = Kind::Sticker;
    old.media = Some(Media {
        proto: None,
        width: None,
        height: None,
    });
    store.add_message(&old).unwrap();

    let mut fake = old.clone();
    fake.sender = "2@s.whatsapp.net".into();
    fake.kind = Kind::Sticker;
    fake.media = Some(Media {
        proto: Some(vec![1, 2]),
        width: None,
        height: None,
    });
    store.add_message(&fake).unwrap();

    assert!(!store.messages("5@g.us", 50, None).unwrap()[0].has_media);
}

const ANA: &str = "1@s.whatsapp.net";
const BIMA: &str = "2@s.whatsapp.net";

// a file of its own for one test, gone when the store removes it
fn temporary_file(name: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("wa-iced-{name}-{}", std::process::id()));
    std::fs::write(&path, "made up").expect("failed to write a test file");

    path
}

fn read_only_message(store: &Store, chat: &str) -> Message {
    let mut messages = store.messages(chat, 50, None).unwrap();
    assert_eq!(messages.len(), 1);

    messages.remove(0)
}

#[test]
fn a_waiting_message_makes_room_for_the_real_one() {
    let store = open_empty();
    let mut waiting = message(ANA, "A", 10);
    waiting.kind = Kind::Waiting;
    waiting.text = String::new();
    assert!(store.add_message(&waiting).unwrap());

    // new for the reader, so it counts as unread
    assert!(store.add_message(&message(ANA, "A", 10)).unwrap());
    assert_eq!(read_only_message(&store, ANA).text, "text of A");

    // a late placeholder must not hide what is already here
    assert!(!store.add_message(&waiting).unwrap());
    assert_eq!(read_only_message(&store, ANA).kind, Kind::Text);
}

#[test]
fn history_fills_in_what_was_not_stored() {
    let store = open_empty();
    let old = message(ANA, "A", 10);
    store.add_message(&old).unwrap();

    let mut complete = old.clone();
    complete.proto = Some(vec![1, 2, 3]);
    complete.is_starred = true;
    complete.expires_at = Some(500);
    store.add_message(&complete).unwrap();

    let proto: Vec<u8> = store
        .lock()
        .query_row("SELECT proto FROM messages", [], |row| row.get(0))
        .unwrap();
    assert_eq!(proto, [1, 2, 3]);
    assert!(read_only_message(&store, ANA).is_starred);
    assert_eq!(store.remove_expired(500).unwrap(), 1);
}

#[test]
fn a_deleted_message_does_not_come_back() {
    let store = open_empty();
    let photo_path = temporary_file("deleted-photo");
    let mut photo = message(ANA, "A", 10);
    photo.kind = Kind::Photo;
    photo.proto = Some(vec![1]);
    store.add_message(&photo).unwrap();
    store.set_media_path(ANA, "A", &photo_path).unwrap();

    store.delete_message(ANA, "A", BIMA, false).unwrap();
    assert!(photo_path.exists());

    store.delete_message(ANA, "A", ANA, false).unwrap();
    store.add_message(&photo).unwrap();

    let deleted = read_only_message(&store, ANA);
    assert!(deleted.is_deleted());
    assert!(!photo_path.exists());

    let has_proto: bool = store
        .lock()
        .query_row("SELECT proto IS NOT NULL FROM messages", [], |row| row.get(0))
        .unwrap();
    assert!(!has_proto);
}

#[test]
fn expired_messages_go_with_everything_that_belongs_to_them() {
    let store = open_empty();
    let photo_path = temporary_file("expired-photo");
    let mut short_lived = message(ANA, "A", 10);
    short_lived.expires_at = Some(100);
    store.add_message(&short_lived).unwrap();
    store.add_message(&message(ANA, "B", 20)).unwrap();
    store.set_media_path(ANA, "A", &photo_path).unwrap();
    store.set_reaction(ANA, "A", ME, "👍").unwrap();

    assert_eq!(store.remove_expired(99).unwrap(), 0);
    assert_eq!(store.remove_expired(100).unwrap(), 1);

    assert_eq!(read_only_message(&store, ANA).id, "B");
    assert!(!photo_path.exists());

    let reaction_count: i64 = store
        .lock()
        .query_row("SELECT COUNT(*) FROM reactions", [], |row| row.get(0))
        .unwrap();
    assert_eq!(reaction_count, 0);
}

#[test]
fn a_kept_message_does_not_expire() {
    let store = open_empty();
    store.set_timer(ANA, 60, 5).unwrap();
    let mut short_lived = message(ANA, "A", 10);
    short_lived.expires_at = Some(70);
    store.add_message(&short_lived).unwrap();

    store.set_kept(ANA, "A", true).unwrap();
    assert_eq!(store.remove_expired(1000).unwrap(), 0);

    store.set_kept(ANA, "A", false).unwrap();
    assert_eq!(store.remove_expired(1000).unwrap(), 1);
}

#[test]
fn an_older_timer_does_not_replace_a_newer_one() {
    let store = open_empty();
    assert_eq!(store.timer(ANA).unwrap(), None);

    store.set_timer(ANA, 60, 100).unwrap();
    store.set_timer(ANA, 900, 50).unwrap();
    assert_eq!(store.timer(ANA).unwrap(), Some(60));

    store.set_timer(ANA, 0, 101).unwrap();
    assert_eq!(store.timer(ANA).unwrap(), Some(0));
}

#[test]
fn my_message_follows_the_timer_of_the_chat() {
    let store = open_empty();
    let mut mine = message(ANA, "local-1", 10);
    mine.from_me = true;
    mine.status = Status::Sending;
    store.add_message(&mine).unwrap();

    store
        .finish_send(ANA, "local-1", "A", &[1], Some(60))
        .unwrap();

    let sent = read_only_message(&store, ANA);
    assert_eq!((sent.id.as_str(), sent.status), ("A", Status::Sent));
    assert_eq!(store.remove_expired(69).unwrap(), 0);
    assert_eq!(store.remove_expired(70).unwrap(), 1);
}

#[test]
fn a_person_has_one_reaction_per_message() {
    let store = open_empty();
    store.add_message(&message("5@g.us", "A", 10)).unwrap();

    store.set_reaction("5@g.us", "A", ANA, "👍").unwrap();
    store.set_reaction("5@g.us", "A", ANA, "🎉").unwrap();
    store.set_reaction("5@g.us", "A", BIMA, "🎉").unwrap();
    store.set_reaction("5@g.us", "A", ME, "👋").unwrap();
    store.set_reaction("5@g.us", "A", ME, "").unwrap();

    let expected = [Reaction {
        emoji: "🎉".into(),
        count: 2,
        is_mine: false,
    }];
    assert_eq!(read_only_message(&store, "5@g.us").reactions, expected);
}

#[test]
fn pinned_chats_come_first() {
    let store = open_empty();
    store.add_message(&message(ANA, "A", 10)).unwrap();
    store.add_message(&message(BIMA, "B", 20)).unwrap();
    store.set_pinned(ANA, 5).unwrap();
    store.set_archived(BIMA, true).unwrap();

    let chats = store.chats().unwrap();
    assert_eq!(chats[0].id, ANA);
    assert!(chats[0].is_pinned && !chats[0].is_archived);
    assert!(!chats[1].is_pinned && chats[1].is_archived);
}

#[test]
fn reading_a_chat_clears_every_unread_mark() {
    let store = open_empty();
    store.add_message(&message(ANA, "A", 10)).unwrap();
    store.add_unread(ANA, true).unwrap();
    store.add_unread(ANA, false).unwrap();
    store.set_marked_unread(ANA, true).unwrap();

    let chat = &store.chats().unwrap()[0];
    assert_eq!((chat.unread, chat.mentions), (2, 1));
    assert!(chat.is_marked_unread);

    store.set_unread(ANA, 0).unwrap();

    let chat = &store.chats().unwrap()[0];
    assert!(!chat.is_unread());
    assert_eq!(chat.mentions, 0);
}

#[test]
fn clearing_a_chat_spares_newer_and_starred_messages() {
    let store = open_empty();

    for (id, sent_at) in [("old", 10), ("starred", 20), ("new", 30)] {
        store.add_message(&message(ANA, id, sent_at)).unwrap();
    }

    store.set_starred(ANA, "starred", true).unwrap();
    store.clear_chat(ANA, 20, false).unwrap();

    let messages = store.messages(ANA, 50, None).unwrap();
    let left: Vec<&str> = messages.iter().map(|message| message.id.as_str()).collect();
    assert_eq!(left, ["starred", "new"]);
}

#[test]
fn receipts_belong_to_my_own_messages_and_keep_the_first_time() {
    let store = open_empty();
    let mut mine = message("5@g.us", "A", 10);
    mine.from_me = true;
    store.add_message(&mine).unwrap();
    store.add_message(&message("5@g.us", "B", 11)).unwrap();

    let read_at = |seconds| Seen {
        read_at: Some(seconds),
        ..Seen::default()
    };

    store.add_receipt("5@g.us", "A", ANA, read_at(20)).unwrap();
    store.add_receipt("5@g.us", "A", ANA, read_at(30)).unwrap();
    store.add_receipt("5@g.us", "B", ANA, read_at(20)).unwrap();

    let receipts: Vec<(String, i64)> = store
        .lock()
        .prepare("SELECT message, read_at FROM receipts")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<_>>()
        .unwrap();
    assert_eq!(receipts, [("A".into(), 20)]);
}

#[test]
fn a_gap_is_asked_for_from_the_message_after_it() {
    let store = open_empty();

    for (id, sent_at) in [("A", 10), ("B", 20), ("C", 30), ("D", 40)] {
        let mut stored = message(ANA, id, sent_at);
        // A and B are from an earlier version
        stored.proto = (sent_at > 20).then(|| vec![1]);
        store.add_message(&stored).unwrap();
    }

    let anchor = store.find_history_gap(ANA, 0, 100).unwrap().unwrap();
    assert_eq!((anchor.id.as_str(), anchor.sent_at), ("C", 30));

    // out of sight, so nobody asks for it
    assert_eq!(store.find_history_gap(ANA, 25, 100).unwrap(), None);

    // the answer covers one message, the next question is about the one before
    store.mark_history_asked(ANA, &anchor, 1).unwrap();
    let anchor = store.find_history_gap(ANA, 0, 100).unwrap().unwrap();
    assert_eq!(anchor.id, "B");

    store.mark_history_asked(ANA, &anchor, 1).unwrap();
    assert_eq!(store.find_history_gap(ANA, 0, 100).unwrap(), None);
}

#[test]
fn the_newest_message_is_asked_for_once_and_unsent_ones_never() {
    let store = open_empty();
    store.add_message(&message(ANA, "A", 10)).unwrap();

    let mut unsent = message(ANA, "local-1", 20);
    unsent.from_me = true;
    unsent.status = Status::Failed;
    store.add_message(&unsent).unwrap();

    let anchor = store.find_history_gap(ANA, 0, 100).unwrap().unwrap();
    assert_eq!(anchor.id, "A");

    store.mark_history_asked(ANA, &anchor, 50).unwrap();
    assert_eq!(store.find_history_gap(ANA, 0, 100).unwrap(), None);
}

#[test]
fn messages_nobody_can_bring_back_leave_no_gap() {
    let store = open_empty();

    for (id, kind) in [("A", Kind::ViewOnce), ("B", Kind::Unsupported), ("C", Kind::Waiting)] {
        let mut stored = message(ANA, id, 10);
        stored.kind = kind;
        store.add_message(&stored).unwrap();
    }

    store.add_message(&message(ANA, "D", 20)).unwrap();
    store.delete_message(ANA, "D", ANA, false).unwrap();

    assert_eq!(store.find_history_gap(ANA, 0, 100).unwrap(), None);
}

#[test]
fn an_empty_chat_stays_in_the_list_until_it_is_deleted() {
    let store = open_empty();
    store.add_message(&message(ANA, "A", 10)).unwrap();
    store.add_message(&message(BIMA, "B", 20)).unwrap();
    store.add_message(&message("5@g.us", "C", 30)).unwrap();
    // a group that was joined but never used
    store.set_chat_name("6@g.us", "Quiet").unwrap();

    store.clear_chat(BIMA, 20, true).unwrap();

    let chats = store.chats().unwrap();
    let ids: Vec<&str> = chats.iter().map(|chat| chat.id.as_str()).collect();
    assert_eq!(ids, ["5@g.us", BIMA, ANA]);
    assert!(chats[1].last.is_none());
    assert_eq!(chats[1].last_at, 20);

    store.delete_chat(BIMA, 20).unwrap();
    assert_eq!(store.chats().unwrap().len(), 2);

    // something newer than the deletion keeps the chat
    store.delete_chat(ANA, 5).unwrap();
    assert_eq!(store.chats().unwrap().len(), 2);
}

#[test]
fn a_group_has_read_a_message_when_everyone_has() {
    let store = open_empty();
    let mine = NewMessage {
        from_me: true,
        sender: ME.into(),
        ..message("5@g.us", "A", 10)
    };
    store.add_message(&mine).unwrap();
    store.set_other_members("5@g.us", 3).unwrap();

    let read = Seen {
        read_at: Some(20),
        ..Seen::default()
    };

    for person in [ANA, BIMA] {
        store.add_receipt("5@g.us", "A", person, read).unwrap();
        assert!(!store.raise_group_status("5@g.us", "A").unwrap());
    }

    let delivered = Seen {
        delivered_at: Some(21),
        ..Seen::default()
    };
    let last_person = "3@s.whatsapp.net";
    store.add_receipt("5@g.us", "A", last_person, delivered).unwrap();
    assert!(store.raise_group_status("5@g.us", "A").unwrap());
    assert_eq!(read_only_message(&store, "5@g.us").status, Status::Delivered);

    store.add_receipt("5@g.us", "A", last_person, read).unwrap();
    assert!(store.raise_group_status("5@g.us", "A").unwrap());
    assert_eq!(read_only_message(&store, "5@g.us").status, Status::Read);
}

#[test]
fn a_quote_knows_whether_it_is_mine() {
    let store = open_empty();
    let mine = NewMessage {
        from_me: true,
        ..message(ANA, "A", 10)
    };
    let answer = NewMessage {
        quote: Some(Quote {
            id: "A".into(),
            sender: "77@lid".into(),
            text: "text of A".into(),
        }),
        ..message(ANA, "B", 20)
    };
    store.add_message(&mine).unwrap();
    store.add_message(&answer).unwrap();

    let messages = store.messages(ANA, 10, None).unwrap();
    let quote = messages[1].quote.as_ref().expect("it answers a message");
    assert!(quote.from_me);
    assert_eq!(quote.text, "text of A");
}
