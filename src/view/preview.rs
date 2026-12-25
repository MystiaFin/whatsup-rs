//! Draws the app without a window, with made-up chats. To look at the result:
//! `WA_ICED_SHOTS=/some/folder cargo test preview -- --ignored`

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::advanced::renderer::{Headless, Style};
use iced::advanced::widget::operation::{Operation, Outcome, black_box};
use iced::advanced::widget::Tree;
use iced::advanced::{Layout, Renderer as _, layout, mouse};
use iced::theme::Mode;
use iced::{Pixels, Point, Rectangle, Renderer, Size, window};
use image::{Rgba, RgbaImage};

use super::style;
use super::wallpaper::Pattern;
use crate::app::{
    App, Avatar, Connection, Dialog, Filter, ForwardDialog, Layer, Menu, Message, MessageAction, Photo, PhotoMessage,
    PhotoState, Screen, ScrollToFound, SelectionMessage, Sticker, ViewerMessage, Zoom,
};
use crate::picture::{self, PhotoPlace};
use crate::store::{Kind, ME, Media, NewMessage, Quote, Seen, Status, Store};
use crate::whatsapp::{Group, Member, StopReason, Update};

const SCALE: f32 = 1.25;
const WIDE: Size = Size::new(1510.0, 800.0);

struct Preview {
    folder: PathBuf,
    store: Arc<Store>,
    app: App,
}

fn draw_picture(path: &Path, width: u32, height: u32) {
    let picture = RgbaImage::from_fn(width, height, |x, y| {
        let red = (x * 255 / width) as u8;
        let blue = (y * 255 / height) as u8;

        Rgba([red, 140, blue, 255])
    });

    picture.save(path).unwrap();
}

fn round_sticker() -> Vec<u8> {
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

struct Line<'a> {
    chat: &'a str,
    sender: &'a str,
    text: &'a str,
    /// minutes before now
    age: i64,
    status: Status,
    kind: Kind,
}

fn add(store: &Store, id: &str, line: Line<'_>) {
    let has_file = matches!(
        line.kind,
        Kind::Photo | Kind::Sticker | Kind::LottieSticker
    );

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

// a short one with a long quote, and the other way round
fn add_answers(store: &Store, chat: &str, sender: &str) {
    let answers = [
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
                sent_at: chrono::Utc::now().timestamp() - 40,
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

fn made_up_store(folder: &Path) -> Arc<Store> {
    use Kind::{LottieSticker, Photo, Sticker, Text, Unsupported, ViewOnce, Waiting};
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
    store.set_unread(GROUP, 3).unwrap();
    store.set_unread("3@s.whatsapp.net", 128).unwrap();

    let long = "A longer message that wraps over more than one line, so the time has to find its \
                place at the end of the last line and never on top of a word.";
    let link = "https://example.com/a/very/long/address/without/any/blank/that/still/has/to/wrap/somewhere/or/it/would/leave/the/bubble/on/the/right";

    let lines: [(&str, &str, &str, &str, i64, Status, Kind); 37] = [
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
        ("g11", GROUP, "me", "On my way", 28, Sent, Text),
        ("g12", GROUP, "me", "Just now", 1, Sending, Text),
        ("g13", GROUP, "me", "This one did not arrive", 1, Failed, Text),
        ("once", GROUP, ANA, "", 27, Sent, ViewOnce),
        ("unsupported", GROUP, ANA, "", 26, Sent, Unsupported),
        ("waiting", GROUP, BIMA, "", 25, Sent, Waiting),
        ("gone", GROUP, ANA, "x", 1, Sent, Text),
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

    store.set_chat_name("102@g.us", "Last year").unwrap();
    store.set_archived("102@g.us", true).unwrap();
    store.set_marked_unread("102@g.us", true).unwrap();
    store.set_pinned(ANA, 1).unwrap();
    store.set_marked_unread(BIMA, true).unwrap();
    store.set_mentions(GROUP, 1).unwrap();

    store
}

fn new_renderer() -> Renderer {
    Renderer::new(style::FONT, Pixels(16.0))
}

impl Preview {
    fn new(folder: PathBuf) -> Self {
        // the task would connect to whatsapp, it only runs when iced polls it
        let store = made_up_store(&folder);
        let (app, task) = App::new(store.clone());
        drop(task);

        let mut preview = Self { folder, store, app };
        preview.send(Message::Rescaled(SCALE));

        preview
    }

    /// Follows the theme and the open chat, the app does this on other threads.
    fn load_pictures(&mut self) {
        let pattern = Pattern::draw(self.app.is_dark(), SCALE);
        self.send(Message::WallpaperDrawn(pattern));

        for id in ["photo", "captioned"] {
            let file = std::fs::read(self.folder.join("made-up-photo.png")).unwrap();
            let place = PhotoPlace::Bubble {
                size: Some((1200, 800)),
                scale: SCALE,
                is_shaded: id == "photo",
            };
            let photo = Photo {
                picture: Some(picture::decode_photo(&file, place).unwrap()),
                state: PhotoState::Ready,
            };

            self.app.photos.insert(id.into(), photo);
        }
    }

    // the third chat has one of each
    fn load_unfinished_photos(&mut self) {
        let small = image::load_from_memory(&std::fs::read(self.folder.join("made-up-photo.png")).unwrap())
            .unwrap()
            .thumbnail(72, 72);
        let mut thumbnail = std::io::Cursor::new(Vec::new());
        small.write_to(&mut thumbnail, image::ImageFormat::Png).unwrap();

        for (id, state) in [
            ("loading", PhotoState::Ready),
            ("too-big", PhotoState::TooBig(25_000_000)),
            ("failed", PhotoState::Failed),
        ] {
            let place = PhotoPlace::Bubble {
                size: Some((1200, 800)),
                scale: SCALE,
                is_shaded: id != "failed",
            };
            let blurred = picture::decode_thumbnail(thumbnail.get_ref(), place).unwrap();
            let photo = Photo {
                picture: Some(blurred),
                state,
            };

            self.app.photos.insert(id.into(), photo);
        }

        self.app.stickers.insert("failed-sticker".into(), Sticker::Failed);
    }

    fn open(&mut self, chat: &str) {
        self.send(Message::OpenChat(chat.into()));

        let photo = std::fs::read(self.folder.join("made-up-photo.png")).unwrap();
        let picture = picture::decode_avatar(&photo).unwrap();
        self.app.own_id = Some("9@s.whatsapp.net".into());

        for id in ["9@s.whatsapp.net", "1@s.whatsapp.net"] {
            let ready = Avatar::Ready(picture.clone());
            self.app.avatars.insert(id.into(), ready);
        }

        let frame = picture::decode_first(round_sticker()).unwrap();
        self.app.stickers.insert("round".into(), Sticker::Paused(frame));
        self.app.stickers.insert(
            "lottie".into(),
            Sticker::Lottie {
                picture: None,
                emoji: Some("🎉".into()),
            },
        );
    }

    fn act(&mut self, id: &str, action: MessageAction) {
        self.send(Message::Act(id.into(), action));
    }

    fn save_viewer(&mut self, name: &str) {
        for id in ["photo", "captioned"] {
            self.send(Message::Viewer(ViewerMessage::Open(id.into())));

            let file = std::fs::read(self.folder.join("made-up-photo.png")).unwrap();
            let photo = picture::decode_photo(&file, PhotoPlace::Viewer).unwrap();
            let loaded = ViewerMessage::Photo(id.into(), PhotoMessage::Loaded(Ok(photo)));
            self.send(Message::Viewer(loaded));

            let thumbnail = picture::decode_square(&file, 65).unwrap();
            self.send(Message::Viewer(ViewerMessage::ThumbnailsLoaded(vec![
                ("photo".into(), Some(thumbnail)),
                ("captioned".into(), None),
            ])));

            self.save(&format!("{name}-viewer-{id}"), WIDE);
        }

        let zoom = Zoom::default().toggled(iced::Vector::new(100.0, 50.0));
        self.send(Message::Viewer(ViewerMessage::Zoom(zoom)));
        self.save(&format!("{name}-viewer-close"), WIDE);
        self.act("captioned", MessageAction::Forward);
        self.save(&format!("{name}-viewer-forward"), WIDE);
        self.send(Message::Escape);
        self.send(Message::Escape);
        assert!(self.app.viewer.is_none());
    }

    // everything that opens from a message
    fn save_message_layers(&mut self, name: &str) {
        let members = ["Ana Example", "~Bima", "Citra Sample"].map(|name| Member {
            id: "1@s.whatsapp.net".into(),
            name: name.into(),
            is_admin: true,
            is_me: false,
        });
        let group = Group {
            members: members.into(),
            i_am_admin: true,
        };
        self.send(Message::GroupLoaded("100@g.us".into(), Ok(group)));

        let at = Point::new(1200.0, 560.0);
        self.send(Message::OpenMenu(Menu::Message("g11".into()), at));
        self.save(&format!("{name}-menu"), WIDE);
        self.send(Message::OpenMenu(Menu::Message("a2".into()), Point::new(700.0, 100.0)));
        self.save(&format!("{name}-menu-other"), WIDE);
        self.send(Message::OpenMenu(Menu::React("g11".into()), at));
        self.save(&format!("{name}-emojis"), WIDE);
        self.act("g06", MessageAction::ShowReactors(at));
        self.save(&format!("{name}-reactors"), WIDE);

        self.act("g11", MessageAction::Delete);
        self.save(&format!("{name}-delete"), WIDE);
        self.act("g11", MessageAction::Forward);
        self.save(&format!("{name}-forward"), WIDE);

        let Some(Layer::Dialog(Dialog::Forward(ForwardDialog { to_chats, .. }))) =
            &mut self.app.layer
        else {
            panic!("the dialog is open");
        };
        to_chats.push("1@s.whatsapp.net".into());
        self.save(&format!("{name}-forward-chosen"), WIDE);

        self.act("g07", MessageAction::Reply);
        self.save(&format!("{name}-reply"), WIDE);
        self.act("g11", MessageAction::Edit);
        self.save(&format!("{name}-edit"), WIDE);
        self.send(Message::StopAnswering);

        self.act("g10", MessageAction::Info);
        self.save(&format!("{name}-info"), WIDE);
        self.send(Message::HidePanel);

        self.act("a1", MessageAction::Select);
        let photo_row = self.app.message("photo").unwrap().row;
        self.send(Message::Select(SelectionMessage::Toggle(photo_row)));
        self.save(&format!("{name}-select"), WIDE);
        self.send(Message::Select(SelectionMessage::Stop));
    }

    /// The search itself waits for a pause in typing, which nobody runs here.
    fn search(&mut self, chat: Option<&str>, text: &str) {
        let hits = self.store.search(text, chat, 50).unwrap();
        let typed = match chat {
            Some(_) => Message::SearchChat(text.into()),
            None => Message::Search(text.into()),
        };

        self.send(typed);
        self.send(Message::SearchDone(
            chat.map(str::to_string),
            text.into(),
            Ok(hits),
        ));
    }

    fn send(&mut self, message: Message) {
        drop(self.app.update(message));
    }

    /// What iced does when something changed: the old state meets the new view.
    fn lay_out(&self, tree: &mut Tree, renderer: &Renderer) {
        let mut element = super::view(&self.app);
        let limits = layout::Limits::new(Size::ZERO, Size::new(1510.0, 800.0));

        tree.diff(&element);
        element.as_widget_mut().layout(tree, renderer, &limits);
    }

    // right after linking, before the first chats arrive
    fn save_first_load(&mut self, name: &str) {
        let chats = std::mem::take(&mut self.app.chats);
        let open_chat = self.app.open_chat.take();

        self.app.screen = Screen::Chats;
        self.app.connection = Connection::Online;
        self.send(Message::WhatsApp(Update::HistoryStarted(Some(40))));
        self.save(&format!("{name}-first-load"), WIDE);

        self.app.chats = chats;
        self.app.open_chat = open_chat;
        self.app.connection = Connection::Online;
        self.app.first_load = None;
    }

    fn save(&mut self, name: &str, size: Size) {
        self.send(Message::Window(window::Event::Resized(size)));
        self.load_pictures();

        let theme = self.app.theme();
        let mut renderer = new_renderer();

        let mut element = super::view(&self.app);
        let mut tree = Tree::new(&element);
        let limits = layout::Limits::new(Size::ZERO, size);
        let window = Rectangle::with_size(size);
        let mut pixels = Vec::new();
        let physical = Size::new((size.width * SCALE) as u32, (size.height * SCALE) as u32);

        // a search scrolls in the first round and shows the place in the second
        for _ in 0..2 {
            let node = element
                .as_widget_mut()
                .layout(&mut tree, &renderer, &limits);

            // does nothing unless a search led to a message
            let mut next: Option<Box<dyn Operation<Message>>> =
                Some(Box::new(ScrollToFound::default()));

            while let Some(mut operation) = next.take() {
                element.as_widget_mut().operate(
                    &mut tree,
                    Layout::new(&node),
                    &renderer,
                    &mut black_box(operation.as_mut()),
                );

                if let Outcome::Chain(following) = operation.finish() {
                    next = Some(following);
                }
            }

            renderer.reset(window);
            element.as_widget().draw(
                &tree,
                &mut renderer,
                &theme,
                &Style {
                    text_color: style::colors(&theme).text,
                },
                Layout::new(&node),
                mouse::Cursor::Unavailable,
                &window,
            );

            let background = style::colors(&theme).surface;
            pixels = renderer.screenshot(physical, SCALE, background);
        }

        RgbaImage::from_raw(physical.width, physical.height, pixels)
            .unwrap()
            .save(self.folder.join(format!("{name}.png")))
            .unwrap();
    }
}

/// iced keeps the state of what was drawn before, and panics when it does not fit.
#[test]
fn messages_can_change_their_shape() {
    let folder = std::env::temp_dir().join(format!("wa-iced-shapes-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut preview = Preview::new(folder.clone());
    preview.open("100@g.us");

    let renderer = new_renderer();
    let mut tree = Tree::empty();
    preview.lay_out(&mut tree, &renderer);

    preview.load_pictures();
    preview.lay_out(&mut tree, &renderer);

    for state in [PhotoState::Failed, PhotoState::TooBig(1), PhotoState::Ready] {
        let photo = Photo {
            picture: None,
            state,
        };

        preview.app.photos.insert("photo".into(), photo);
        preview.lay_out(&mut tree, &renderer);
    }

    preview.app.stickers.clear();
    preview.lay_out(&mut tree, &renderer);

    preview.app.stickers.insert("round".into(), Sticker::Failed);
    preview.lay_out(&mut tree, &renderer);

    let frame = picture::decode_first(round_sticker()).unwrap();
    preview.app.stickers.insert("round".into(), Sticker::Paused(frame));
    preview.lay_out(&mut tree, &renderer);

    for id in ["g01", "photo", "captioned", "round", "g07"] {
        let sender = if id == "g01" || id == "g07" { "1@s.whatsapp.net" } else { "me" };
        preview.store.delete_message("100@g.us", id, sender, false).unwrap();
        preview.send(Message::OpenChat("100@g.us".into()));
        preview.lay_out(&mut tree, &renderer);
    }

    // a reaction comes and goes, and a placeholder turns into the message
    for emoji in ["👍", ""] {
        preview.store.set_reaction("100@g.us", "g12", "1@s.whatsapp.net", emoji).unwrap();
        preview.send(Message::WhatsApp(Update::ChatsChanged));
        preview.lay_out(&mut tree, &renderer);
    }

    // marks, menus and what stands above the field
    for message in [
        Message::Act("g11".into(), MessageAction::Select),
        Message::Select(SelectionMessage::Stop),
        Message::OpenMenu(Menu::Message("g11".into()), Point::ORIGIN),
        Message::Act("g11".into(), MessageAction::Reply),
        Message::Act("g11".into(), MessageAction::Edit),
        Message::StopAnswering,
        Message::Act("g10".into(), MessageAction::Info),
        Message::HidePanel,
        Message::Viewer(ViewerMessage::Open("photo".into())),
        Message::Viewer(ViewerMessage::Next),
        Message::Viewer(ViewerMessage::Close),
    ] {
        preview.send(message);
        preview.lay_out(&mut tree, &renderer);
    }

    let decrypted = Line {
        chat: "100@g.us",
        sender: "2@s.whatsapp.net",
        text: "Here is what you waited for",
        age: 25,
        status: Status::Sent,
        kind: Kind::Text,
    };
    add(&preview.store, "waiting", decrypted);
    preview.send(Message::WhatsApp(Update::ChatsChanged));
    preview.lay_out(&mut tree, &renderer);

    preview.send(Message::Filter(Filter::Archived));
    preview.lay_out(&mut tree, &renderer);
    preview.send(Message::ShowAllChats);
    preview.lay_out(&mut tree, &renderer);

    // the list moves up by one, and with two days in it a day lands on a message
    let line = Line {
        chat: "100@g.us",
        sender: "1@s.whatsapp.net",
        text: "I am at the station",
        age: 0,
        status: Status::Sent,
        kind: Kind::Text,
    };
    add(&preview.store, "new", line);
    preview.send(Message::WhatsApp(Update::ChatsChanged));
    preview.lay_out(&mut tree, &renderer);

    preview.open("1@s.whatsapp.net");
    preview.lay_out(&mut tree, &renderer);

    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
#[ignore = "writes pictures to look at, see the top of the file"]
fn preview() {
    let folder = PathBuf::from(std::env::var("WA_ICED_SHOTS").expect("set WA_ICED_SHOTS"));
    let mut preview = Preview::new(folder);

    for (name, mode) in [("dark", Mode::Dark), ("light", Mode::Light)] {
        preview.send(Message::SystemTheme(mode));
        preview.app.open_chat = None;
        preview.save(&format!("{name}-empty"), WIDE);

        preview.open("100@g.us");
        preview.save(&format!("{name}-chat"), WIDE);
        preview.save(&format!("{name}-tall"), Size::new(1100.0, 2600.0));

        preview.save_message_layers(name);
        preview.save_viewer(name);

        preview.open("2@s.whatsapp.net");
        preview.load_unfinished_photos();
        preview.save(&format!("{name}-unfinished"), Size::new(1100.0, 1600.0));
        preview.open("100@g.us");

        preview.send(Message::Filter(Filter::Archived));
        preview.save(&format!("{name}-archive"), WIDE);
        preview.send(Message::ShowAllChats);

        preview.search(None, "ok");
        preview.send(Message::ShowChatSearch);
        preview.save(&format!("{name}-search"), WIDE);
        preview.search(Some("100@g.us"), "the");
        preview.send(Message::OpenHit("100@g.us".into(), "g04".into()));
        preview.save(&format!("{name}-found"), WIDE);
        preview.save(&format!("{name}-narrow"), Size::new(860.0, 700.0));
        preview.search(None, "zzz");
        preview.save(&format!("{name}-nothing"), WIDE);
        preview.send(Message::Escape);
        preview.send(Message::Escape);
        preview.send(Message::HideTint("g04".into()));

        preview.send(Message::Finished(Err("Not sent: no connection".into())));
        preview.save(&format!("{name}-toast"), WIDE);
        preview.app.toast = None;

        for (reason, shot) in [
            (StopReason::LoggedOut, "stopped"),
            (StopReason::CodeExpired, "expired"),
        ] {
            preview.app.screen = Screen::Stopped(reason);
            preview.save(&format!("{name}-{shot}"), Size::new(900.0, 600.0));
        }

        preview.save_first_load(name);
    }
}
