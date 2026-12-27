use std::path::Path;
use std::sync::Arc;

use image::{Rgba, RgbaImage};
use whatsapp_rust::prelude::{MessageField, ProtoMessage, wa};

use crate::store::{FileFacts, Kind, ME, Media, NewMessage, Quote, Seen, Status, Store};

pub fn draw_picture(path: &Path, width: u32, height: u32) {
    let picture = RgbaImage::from_fn(width, height, |x, y| {
        let red = (x * 255 / width) as u8;
        let blue = (y * 255 / height) as u8;

        Rgba([red, 140, blue, 255])
    });

    picture.save(path).unwrap();
}

pub fn round_sticker() -> Vec<u8> {
    let picture = RgbaImage::from_fn(512, 512, |x, y| {
        let distance = (x as f32 - 256.0).hypot(y as f32 - 256.0);

        if distance < 230.0 {
            Rgba([255, 200, 60, 255])
        } else {
            Rgba([0, 0, 0, 0])
        }
    });

    let mut bytes = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut bytes, image::ImageFormat::WebP)
        .unwrap();

    bytes.into_inner()
}

pub struct Line<'a> {
    pub chat: &'a str,
    pub sender: &'a str,
    pub text: &'a str,
    // minutes before now
    pub age: i64,
    pub status: Status,
    pub kind: Kind,
}

pub fn add(store: &Store, id: &str, line: Line<'_>) {
    let is_sticker = matches!(line.kind, Kind::Sticker | Kind::LottieSticker);
    let has_file = is_sticker || line.kind.has_file();
    let is_document = line.kind == Kind::Document;

    store
        .add_message(&NewMessage {
            chat: line.chat.into(),
            id: id.into(),
            sender: line.sender.into(),
            from_me: line.sender == "me",
            text: line.text.into(),
            sent_at: chrono::Utc::now().timestamp() - line.age * 60,
            status: line.status,
            kind: line.kind,
            media: has_file.then(|| Media {
                proto: (!id.starts_with("lost")).then(|| vec![1]),
                width: Some(1200),
                height: Some(800),
                facts: FileFacts {
                    name: is_document.then(|| "Route and packing list.pdf".into()),
                    size: Some(1_300_000),
                    seconds: (!is_document && line.kind != Kind::Photo).then_some(65),
                    pages: is_document.then_some(12),
                    wave: (line.kind == Kind::Voice).then(|| (0..64_u32).map(|bar| (bar * 37 % 101) as u8).collect()),
                },
            }),
            ..NewMessage::default()
        })
        .unwrap();
}

fn seen(read_at: Option<i64>) -> Seen {
    Seen {
        delivered_at: Some(1_700_000_000),
        read_at,
        played_at: None,
    }
}

fn add_forwarded(store: &Store, chat: &str) {
    for (id, from_me, score) in [("f1", false, 1), ("f2", true, 7)] {
        let mut context = wa::ContextInfo::default();
        context.is_forwarded = Some(true);
        context.forwarding_score = Some(score);

        let mut words = wa::message::ExtendedTextMessage::default();
        words.text = Some("Passed on".into());
        words.context_info = MessageField::some(context);

        let mut message = wa::Message::default();
        message.extended_text_message = MessageField::some(words);

        store
            .add_message(&NewMessage {
                chat: chat.into(),
                id: id.into(),
                sender: if from_me { ME } else { chat }.into(),
                from_me,
                text: "Passed on".into(),
                sent_at: chrono::Utc::now().timestamp() - 52 * 60,
                proto: Some(message.encode_to_vec()),
                ..NewMessage::default()
            })
            .unwrap();
    }
}

// a short one with a long quote, and the other way round
const FORMATS: &str = "5@s.whatsapp.net";
const LONG: &str = "One\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\neleven\ntwelve\nthirteen\nfourteen";

fn add_answers(store: &Store, chat: &str, sender: &str) {
    let answers = [
        ("a3", ME, "Nice", "photo", "Photo"),
        ("a4", sender, "I will bring the shoes this time, promised", "captioned", "The wall from last time, it has a caption that is wider than the photo above it"),
        ("a1", ME, "Yes", "g04", "A longer message that wraps over more than one line, so the time has to find its place\nsecond line\nthird\nfourth"),
        ("a2", sender, "This is a longer answer to a short message, it wraps too when the bubble is full", "g03", "Me"),
    ];

    for (id, sender, text, quote_id, quote_text) in answers {
        store
            .add_message(&NewMessage {
                chat: chat.into(),
                id: id.into(),
                sender: sender.into(),
                from_me: sender == ME,
                text: text.into(),
                // those to photos are further up
                sent_at: chrono::Utc::now().timestamp() - if matches!(id, "a3" | "a4") { 85 * 60 } else { 40 },
                quote: Some(Quote {
                    id: quote_id.into(),
                    sender: "2@s.whatsapp.net".into(),
                    text: quote_text.into(),
                }),
                ..NewMessage::default()
            })
            .unwrap();
    }
}

pub fn made_up_store(folder: &Path) -> Arc<Store> {
    use Kind::{
        Audio, Document, Gif, LottieSticker, Photo, Sticker, Text, Unsupported, Video, VideoNote,
        ViewOnce, Voice, Waiting,
    };
    use Status::{Delivered, Failed, Read, Sending, Sent};

    const GROUP: &str = "100@g.us";
    const ANA: &str = "1@s.whatsapp.net";
    const BIMA: &str = "2@s.whatsapp.net";
    const DAY: i64 = 24 * 60;

    let store = Arc::new(Store::open(Path::new(":memory:")).unwrap());

    store.set_chat_name(GROUP, "Weekend climbing trip planning group with a very long name").unwrap();
    store.set_chat_name("101@g.us", "Book club").unwrap();
    store.set_full_name(ANA, "Ana Example").unwrap();
    store.set_push_name(BIMA, "Bima").unwrap();
    store.set_full_name("3@s.whatsapp.net", "Citra Sample").unwrap();
    store.set_full_name("4@s.whatsapp.net", "Dewi Placeholder").unwrap();
    store.set_full_name("5@s.whatsapp.net", "مثال طويل لاسم شخص لا يتسع له المكان هنا أبدا").unwrap();
    store.link_ids("221234567890123@lid", "12025550143@s.whatsapp.net").unwrap();
    store.set_full_name("12025550143@s.whatsapp.net", "Eka Example").unwrap();
    store.set_unread(GROUP, 3).unwrap();
    store.set_unread("3@s.whatsapp.net", 128).unwrap();

    let long = "A longer message that wraps over more than one line, so the time has to find its \
                place at the end of the last line and never on top of a word.";
    let link = "https://example.com/a/very/long/address/without/any/blank/that/still/has/to/wrap/somewhere/or/it/would/leave/the/bubble/on/the/right";

    let lines: [(&str, &str, &str, &str, i64, Status, Kind); 53] = [
        ("g01", GROUP, ANA, "Who is coming on Saturday?", 3 * DAY, Sent, Text),
        ("g02", GROUP, ANA, "We leave early", 3 * DAY - 1, Sent, Text),
        ("g03", GROUP, "me", "Me", 3 * DAY - 2, Read, Text),
        ("g04", GROUP, BIMA, long, DAY + 40, Sent, Text),
        ("g05", GROUP, BIMA, link, DAY + 39, Sent, Text),
        ("photo", GROUP, "me", "", DAY + 20, Read, Photo),
        ("captioned", GROUP, ANA, "The wall from last time, it has a caption that is wider than the photo above it", DAY + 10, Sent, Photo),
        ("g06", GROUP, "me", "One\nTwo\nThree", 90, Delivered, Text),
        ("round", GROUP, "me", "", 80, Read, Sticker),
        ("lottie", GROUP, BIMA, "", 70, Sent, LottieSticker),
        ("lost", GROUP, BIMA, "", 60, Sent, Sticker),
        ("g07", GROUP, ANA, "ok", 50, Sent, Text),
        ("g08", GROUP, ANA, "مرحبا، هل أنت قادم يوم السبت معنا إلى الجبل؟", 49, Sent, Text),
        ("g09", GROUP, "me", "ok", 30, Read, Text),
        ("g10", GROUP, "me", "See you there 👋", 29, Delivered, Text),
        ("g11", GROUP, "me", "On my way, @221234567890123 comes too", 28, Sent, Text),
        ("g12", GROUP, "me", "Just now", 1, Sending, Text),
        ("g13", GROUP, "me", "This one did not arrive", 1, Failed, Text),
        ("once", GROUP, ANA, "", 27, Sent, ViewOnce),
        ("unsupported", GROUP, ANA, "", 26, Sent, Unsupported),
        ("waiting", GROUP, BIMA, "", 25, Sent, Waiting),
        ("gone", GROUP, ANA, "x", 1, Sent, Text),
        ("w1", FORMATS, "me", "*Bold*, _italic_, ~gone~ and `code`, *_both_*, but 2*3*4 and snake_case_name stay\n- one\n- two with a very long line that goes on and on until it wraps around\n1. first\n> someone said this\n> and that, on more than one line, so the bar has to be as high as the words\nthen", 60, Read, Text),
        ("w2", FORMATS, FORMATS, "```\nlet total = first + second;\n    print(total);\n```", 59, Sent, Text),
        ("w3", FORMATS, FORMATS, "👋🏽", 58, Sent, Text),
        ("w4", FORMATS, "me", "🎉🎉", 57, Read, Text),
        ("w5", FORMATS, FORMATS, "🇮🇩 👨‍👩‍👧 ❤️", 56, Sent, Text),
        ("w6", FORMATS, FORMATS, "Write to shop@example.com or call +1 202-555-0143, see https://example.com/_a_", 55, Sent, Text),
        ("w7", FORMATS, "me", LONG, 54, Read, Text),
        ("w8", FORMATS, "me", "gone", 53, Read, Text),
        ("p1", ANA, ANA, "I packed the blue tent", DAY, Sent, Text),
        ("p2", BIMA, "me", "Bring two ropes please", DAY + 5, Read, Text),
        ("lost-photo", BIMA, BIMA, "", DAY + 10, Sent, Photo),
        ("loading", BIMA, BIMA, "", DAY + 9, Sent, Photo),
        ("too-big", BIMA, "me", "", DAY + 8, Read, Photo),
        ("failed", BIMA, BIMA, "With words", DAY + 7, Sent, Photo),
        ("failed-sticker", BIMA, BIMA, "", DAY + 6, Sent, Sticker),
        ("p3", "3@s.whatsapp.net", "3@s.whatsapp.net", long, 2, Sent, Text),
        ("p4", "4@s.whatsapp.net", "4@s.whatsapp.net", "", 2 * DAY, Sent, Sticker),
        ("p5", "5@s.whatsapp.net", "me", "", 3 * DAY, Delivered, Photo),
        ("p6", "101@g.us", BIMA, "Chapter 4", 4 * DAY, Sent, Text),
        ("p7", "6@s.whatsapp.net", "6@s.whatsapp.net", "x", 9 * DAY, Sent, Text),
        ("p8", "7@s.whatsapp.net", "me", "hello", 20 * DAY, Sent, Text),
        ("p9", "102@g.us", BIMA, "Old plans", 40 * DAY, Sent, Text),
        ("p10", "8@s.whatsapp.net", "8@s.whatsapp.net", "", 5 * DAY, Sent, ViewOnce),
        ("video", "10@s.whatsapp.net", "10@s.whatsapp.net", "", 5, Sent, Video),
        ("gif", "10@s.whatsapp.net", "me", "With words", 4, Read, Gif),
        ("note", "10@s.whatsapp.net", "10@s.whatsapp.net", "", 4, Sent, VideoNote),
        ("voice", "10@s.whatsapp.net", "10@s.whatsapp.net", "", 3, Sent, Voice),
        ("audio", "10@s.whatsapp.net", "me", "", 3, Read, Audio),
        ("lost-document", "10@s.whatsapp.net", "me", "", 2, Read, Document),
        ("document", "10@s.whatsapp.net", "10@s.whatsapp.net", "Here is the plan", 1, Sent, Document),
        ("document-2", "10@s.whatsapp.net", "me", "", 1, Read, Document),
    ];

    for (id, chat, sender, text, age, status, kind) in lines {
        let line = Line {
            chat,
            sender,
            text,
            age,
            status,
            kind,
        };

        add(&store, id, line);
    }

    store.delete_message(GROUP, "gone", ANA, false).unwrap();
    store
        .delete_message("6@s.whatsapp.net", "p7", "6@s.whatsapp.net", false)
        .unwrap();

    draw_picture(&folder.join("made-up-photo.png"), 1200, 800);

    // deleting a message removes its file, so each has its own
    for id in ["photo", "captioned"] {
        let photo = folder.join(format!("{id}.png"));

        draw_picture(&photo, 1200, 800);
        store.set_media_path(GROUP, id, &photo).unwrap();
    }

    for (message, sender, emoji) in [
        ("g04", ANA, "👍"),
        ("g06", ANA, "🎉"),
        ("g06", BIMA, "🎉"),
        ("g06", "me", "👋"),
        ("photo", ANA, "👍"),
        ("round", BIMA, "🎉"),
    ] {
        store.set_reaction(GROUP, message, sender, emoji).unwrap();
    }

    store.edit_message(GROUP, "g09", "me", true, "ok, see you").unwrap();
    store.edit_message(GROUP, "g07", ANA, false, "ok then").unwrap();
    store.set_starred(GROUP, "g07", true).unwrap();
    store.set_starred(GROUP, "g09", true).unwrap();

    store.set_pinned_until(GROUP, "g04", i64::MAX).unwrap();
    store.set_pinned_until(GROUP, "g09", i64::MAX - 1).unwrap();
    store.add_receipt(GROUP, "g10", ANA, seen(Some(1_700_000_000))).unwrap();
    store.add_receipt(GROUP, "g10", BIMA, seen(None)).unwrap();
    add_answers(&store, GROUP, ANA);
    add_forwarded(&store, FORMATS);
    store.delete_message(FORMATS, "w8", "me", true).unwrap();

    for group in [GROUP, "101@g.us"] {
        store.set_group_members(group, &[ANA, BIMA, "3@s.whatsapp.net"].map(String::from)).unwrap();
    }

    store.set_chat_name("102@g.us", "Last year").unwrap();
    store.set_archived("102@g.us", true).unwrap();
    store.set_marked_unread("102@g.us", true).unwrap();
    store.set_pinned(ANA, 1).unwrap();
    store.set_marked_unread(BIMA, true).unwrap();
    store.set_mentions(GROUP, 1).unwrap();

    store
}
