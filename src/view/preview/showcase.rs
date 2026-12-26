// friendly chats for the pictures in the readme. nobody in them is real
use std::path::Path;
use std::sync::Arc;

use image::{Rgba, RgbaImage};

use super::made_up::{Line, add};
use crate::store::{Kind, Status, Store};

pub const GROUP: &str = "100@g.us";
const MAYA: &str = "1@s.whatsapp.net";
const LEO: &str = "2@s.whatsapp.net";
const NOOR: &str = "3@s.whatsapp.net";
const FINN: &str = "4@s.whatsapp.net";
const BOOKS: &str = "101@g.us";
const MUM: &str = "5@s.whatsapp.net";
const BAKERY: &str = "6@s.whatsapp.net";

// who has a picture, and the colours it goes through
pub const PORTRAITS: [(&str, [u8; 3], [u8; 3]); 8] = [
    (GROUP, [255, 176, 102], [94, 92, 180]),
    (MAYA, [255, 138, 128], [255, 209, 128]),
    (LEO, [77, 182, 172], [38, 90, 150]),
    (NOOR, [186, 104, 200], [255, 171, 200]),
    (FINN, [120, 190, 90], [240, 220, 110]),
    (BOOKS, [141, 110, 99], [240, 200, 150]),
    (MUM, [240, 98, 146], [149, 117, 205]),
    ("9@s.whatsapp.net", [79, 195, 247], [129, 212, 160]),
];

pub fn showcase_store() -> Arc<Store> {
    use Kind::{Document, Photo, Text, Voice};
    use Status::{Delivered, Read, Sent};

    const HOUR: i64 = 60;
    const DAY: i64 = 24 * HOUR;

    let store = Arc::new(Store::open(Path::new(":memory:")).unwrap());

    for (chat, name) in [(GROUP, "Mountain weekend 🌄"), (BOOKS, "Book club")] {
        store.set_chat_name(chat, name).unwrap();
    }

    for (person, name) in [
        (MAYA, "Maya"),
        (LEO, "Leo"),
        (NOOR, "Noor"),
        (FINN, "Finn"),
        (MUM, "Mum"),
        (BAKERY, "Corner Bakery"),
    ] {
        store.set_full_name(person, name).unwrap();
    }

    store.set_unread(NOOR, 2).unwrap();
    store.set_unread(BOOKS, 5).unwrap();

    let lines = [
        ("s01", GROUP, MAYA, "The hut has four beds left for Saturday!", 34, Sent, Text),
        ("s02", GROUP, "me", "Book them, I am in 🙌", 32, Read, Text),
        ("photo", GROUP, LEO, "", 27, Sent, Photo),
        ("s03", GROUP, LEO, "This is the view from the last ridge", 26, Sent, Text),
        ("s04", GROUP, "me", "Wow. What time do we have to start?", 21, Read, Text),
        ("voice", GROUP, MAYA, "", 17, Sent, Voice),
        ("s05", GROUP, LEO, "Six at the station, I bring breakfast 🥐", 12, Sent, Text),
        ("s06", GROUP, "me", "Perfect, see you there", 9, Read, Text),
        ("n1", NOOR, NOOR, "Did you see the new trailer?", 48, Sent, Text),
        ("n2", NOOR, NOOR, "We have to watch it together 🍿", 47, Sent, Text),
        ("f1", FINN, "me", "Thanks for the help today!", 3 * HOUR, Read, Text),
        ("b1", BOOKS, FINN, "Chapter 4 was the best so far", 5 * HOUR, Sent, Text),
        ("m1", MUM, "me", "Landed safely, call you tonight", DAY, Delivered, Text),
        ("m2", MAYA, MAYA, "", DAY + HOUR, Sent, Photo),
        ("l1", LEO, "me", "", 2 * DAY, Read, Document),
        ("c1", BAKERY, BAKERY, "Your order is ready to pick up", 3 * DAY, Sent, Text),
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

    store
}

// a sunset behind three rows of mountains
pub fn draw_mountains(path: &Path, width: u32, height: u32) {
    const ROWS: [(f32, f32, f32, [u8; 3]); 3] = [
        (0.52, 0.10, 5.0, [124, 104, 158]),
        (0.66, 0.09, 8.0, [78, 70, 124]),
        (0.82, 0.07, 6.0, [36, 38, 76]),
    ];

    let picture = RgbaImage::from_fn(width, height, |x, y| {
        let (across, down) = (x as f32 / width as f32, y as f32 / height as f32);
        let from_sun = ((across - 0.68) * 1.5).hypot(down - 0.40);
        let mut color = mix([255, 170, 120], [255, 224, 170], down * 1.6);

        if from_sun < 0.09 {
            color = [255, 246, 214];
        }

        for (place, (level, rise, count, row_color)) in ROWS.into_iter().enumerate() {
            let angle = across * count + place as f32 * 1.7;
            let ridge = angle.sin() + 0.5 * (angle * 2.3).sin() + 0.12 * (angle * 9.0).sin();

            if down > level - rise * ridge {
                color = row_color;
            }
        }

        Rgba([color[0], color[1], color[2], 255])
    });

    picture.save(path).unwrap();
}

pub fn draw_portrait(top: [u8; 3], bottom: [u8; 3]) -> Vec<u8> {
    const SIDE: u32 = 200;

    let picture = RgbaImage::from_fn(SIDE, SIDE, |x, y| {
        let color = mix(top, bottom, (x + y) as f32 / (2 * SIDE) as f32);

        Rgba([color[0], color[1], color[2], 255])
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut bytes, image::ImageFormat::Png).unwrap();

    bytes.into_inner()
}

fn mix(from: [u8; 3], to: [u8; 3], share: f32) -> [u8; 3] {
    let share = share.clamp(0.0, 1.0);

    std::array::from_fn(|part| {
        let (from, to) = (f32::from(from[part]), f32::from(to[part]));

        (from + (to - from) * share) as u8
    })
}
