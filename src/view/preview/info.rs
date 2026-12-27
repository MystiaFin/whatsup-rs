use super::*;
use whatsapp_rust::prelude::{ProtoMessage, wa};

use crate::whatsapp::Business;
use crate::store::{Collection, FileFacts, Media, NewMessage};

const ANA: &str = "1@s.whatsapp.net";
const TALL: Size = Size::new(1510.0, 1500.0);

// every page behind the name of a chat
pub fn steps() -> Vec<Message> {
    let open = |id: &str| Message::Info(InfoMessage::Open(id.into()));
    let mut steps = vec![open("100@g.us")];

    for message in [
        InfoMessage::ShowShared(Collection::Media),
        InfoMessage::ShowShared(Collection::Links),
        InfoMessage::ShowShared(Collection::Documents),
        InfoMessage::ShowEverywhere,
        InfoMessage::LeavePage,
        InfoMessage::ShowStarred,
        InfoMessage::ShowEncryption,
        InfoMessage::LeavePage,
    ] {
        steps.push(Message::Info(message));
    }

    steps.extend([open(ANA), Message::HidePanel]);

    steps
}

impl Preview {
    pub fn save_group_info(&mut self, name: &str) {
        self.send(Message::Info(InfoMessage::Open("100@g.us".into())));
        self.save(&format!("{name}-info-group"), TALL);
        let at = Point::new(1250.0, 500.0);
        self.send(Message::OpenMenu(Menu::Member(ANA.into()), at.into()));
        self.save(&format!("{name}-member-menu"), WIDE);
        self.send(Message::HidePanel);
        self.send(Message::CloseLayer);
    }

    pub fn save_contact_info(&mut self, name: &str) {
        self.add_shared_things();
        self.open(ANA);
        self.send(Message::Info(InfoMessage::Open(ANA.into())));
        self.send(Message::Info(InfoMessage::AboutLoaded(ANA.into(), Ok(Some("Climbing".into())))));
        self.send(Message::Blocking(crate::app::BlockingMessage::Loaded(Ok(Default::default()))));

        let file = std::fs::read(self.folder.join("made-up-photo.png")).unwrap();
        let tile = picture::decode_tile(&file, 139, 139, 7.5).unwrap();

        for number in 0..5 {
            let loaded = InfoMessage::TileLoaded(format!("shared-{number}"), Some(tile.clone()));
            self.send(Message::Info(loaded));
        }

        for id in ["shared-6", "shared-7"] {
            let place = PhotoPlace::Bubble {
                size: Some(if id == "shared-6" { (1200, 630) } else { (1, 1) }),
                scale: SCALE,
                is_shaded: false,
                is_round: false,
            };
            let photo = Photo {
                picture: Some(picture::decode_photo(&file, place).unwrap()),
                state: PhotoState::Ready,
                motion: None,
            };

            self.app.photos.insert(id.into(), photo);
        }

        self.save(&format!("{name}-info-contact"), TALL);

        for (shot, message) in [
            ("media", InfoMessage::ShowShared(Collection::Media)),
            ("links", InfoMessage::ShowShared(Collection::Links)),
            ("docs", InfoMessage::ShowShared(Collection::Documents)),
            ("everywhere", InfoMessage::ShowEverywhere),
            ("starred", InfoMessage::ShowStarred),
            ("no-code", InfoMessage::ShowEncryption),
            ("code", InfoMessage::CodeLoaded(ANA.into(), Ok("0123456789".repeat(6)))),
        ] {
            self.send(Message::Info(message));
            self.save(&format!("{name}-info-{shot}"), WIDE);
        }

        // someone new, who sells something
        const SHOP: &str = "12025550143@s.whatsapp.net";
        let business = Business {
            category: Some("Sports shop".into()),
            description: Some("Shoes and ropes for the wall".into()),
            address: Some("Example Street 1".into()),
            hours: vec![("Monday".into(), "9:00 AM - 5:00 PM".into()), ("Sunday".into(), "Open 24 hours".into())],
            email: Some("shop@example.com".into()),
            websites: vec!["https://example.com".into()],
        };
        self.open(SHOP);

        for message in [
            InfoMessage::Open(SHOP.into()),
            InfoMessage::BusinessLoaded(SHOP.into(), Ok(Some(business))),
            InfoMessage::AboutLoaded(SHOP.into(), Ok(Some("Open again".into()))),
        ] {
            self.send(Message::Info(message));
        }

        self.save(&format!("{name}-info-business"), TALL);
        self.send(Message::ShareContact(SHOP.into()));
        self.save(&format!("{name}-share-contact"), WIDE);
        self.send(Message::CloseLayer);
        self.send(Message::HidePanel);
    }

    fn add_shared_things(&self) {
        let now = chrono::Utc::now().timestamp();
        let link = "Look at this: https://example.com/routes/north";

        // one with a large picture, one with a small one
        let card = |is_large: bool| {
            let mut card = wa::message::ExtendedTextMessage::default();
            card.title = Some("The north side in spring, everything you need to know about the way up and back".into());
            card.description = Some("Twelve easy routes with pictures and a map to print".into());
            card.jpeg_thumbnail = Some(vec![1]);

            if is_large {
                card.thumbnail_direct_path = Some("/made/up".into());
                card.media_key = Some(vec![1]);
                card.thumbnail_width = Some(1200);
                card.thumbnail_height = Some(630);
            }

            Media {
                proto: Some(card.encode_to_vec()),
                width: card.thumbnail_width,
                height: card.thumbnail_height,
                ..Media::default()
            }
        };

        for (number, kind, text) in [
            (0, Kind::Photo, ""),
            (1, Kind::Video, ""),
            (2, Kind::Photo, ""),
            (3, Kind::Photo, ""),
            (4, Kind::Photo, ""),
            (5, Kind::Document, ""),
            (6, Kind::Text, link),
            (7, Kind::Text, "https://example.com/map"),
        ] {
            let name = (kind == Kind::Document).then(|| String::from("Packing list.pdf"));
            let media = Media {
                proto: Some(vec![1]),
                width: Some(1200),
                height: Some(800),
                facts: FileFacts {
                    name,
                    size: Some(80_000),
                    seconds: (kind == Kind::Video).then_some(14),
                    ..FileFacts::default()
                },
            };
            let message = NewMessage {
                chat: ANA.into(),
                id: format!("shared-{number}"),
                sender: ANA.into(),
                text: text.into(),
                // the links are the newest, some others are from another month
                sent_at: match kind {
                    Kind::Text => now - 10 + number,
                    _ => now - (number * number * 4 + 1) * 24 * 60 * 60,
                },
                status: Status::Sent,
                kind,
                media: Some(if kind == Kind::Text { card(number == 6) } else { media }),
                is_starred: number == 6 || number == 2,
                ..NewMessage::default()
            };

            self.store.add_message(&message).unwrap();
        }

        self.store.set_timer(ANA, 7 * 24 * 60 * 60, 1).unwrap();
    }
}
