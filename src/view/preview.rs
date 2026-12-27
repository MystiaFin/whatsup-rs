// Draws the app without a window, with made-up chats. To look at the result:
// `WHATSUP_SHOTS=/some/folder cargo test preview -- --ignored`
// With `WHATSUP_ONLY=menu` only the pictures with this in their name.

mod info;
mod lock;
mod made_up;
mod showcase;
mod side;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iced::advanced::renderer::{Headless, Style};
use iced::advanced::widget::operation::{Operation, Outcome, black_box};
use iced::advanced::widget::Tree;
use iced::advanced::{Layout, Renderer as _, Shell, clipboard, layout, mouse};
use iced::futures::executor::block_on;
use iced::theme::Mode;
use iced::{Event, Pixels, Point, Rectangle, Renderer, Size, window};
use image::RgbaImage;

use self::made_up::{Line, add, made_up_store, round_sticker};
use super::style;
use super::wallpaper::Pattern;
use crate::app::{NumberMessage, 
    ProfileField, ProfileMessage, SettingsMessage, SettingsPart,
    Anchor, App, AppearanceMessage, Avatar, ChatAction, ChatMessage, ChatSelectionMessage, Connection, ContactMessage, Dialog, NewChatMessage, NewGroupMessage,
    DraftMessage, EmojiMessage, FilmMessage, Filter, ForwardDialog, InfoMessage, Layer, Menu,
    Message, MessageAction, Photo, PhotoMessage, PhotoState, PicturesMessage, ReadyFilm, StartMessage,
    RecordingMessage, Screen, ScrollToMessage, SearchMessage, SelectionMessage, SoundMessage,
    StartedRecording, Sticker, ViewerMessage, Zoom, bubble_id, prepare_now,
};
use crate::media::film::Film;
use crate::media::movie::tests::sample;
use crate::media::recording::Recording;
use crate::picture::{self, PhotoPlace};
use crate::store::{Contact, Kind, Status, Store};
use crate::whatsapp::{Username, Activity, ActivityChange, Group, Member, PictureSource, StopReason, Update};

const SCALE: f32 = 1.25;
const WIDE: Size = Size::new(1510.0, 800.0);

struct Preview {
    folder: PathBuf,
    store: Arc<Store>,
    app: App,
    // how long ago the first frame was, none shows what moves at its end
    age: Option<Duration>,
    // rests there long enough to see the name of a button
    pointer: Option<Point>,
}

fn new_renderer() -> Renderer {
    Renderer::new(style::FONT, Pixels(16.0))
}

impl Preview {
    fn new(folder: PathBuf) -> Self {
        let store = made_up_store(&folder);

        Self::with_store(folder, store)
    }

    fn with_store(folder: PathBuf, store: Arc<Store>) -> Self {
        // the task would connect to whatsapp, it only runs when iced polls it
        let (app, task) = App::new(store.clone());
        drop(task);

        let mut preview = Self { folder, store, app, age: None, pointer: None };
        preview.send(Message::Appearance(AppearanceMessage::Rescaled(SCALE)));

        preview
    }

    // Follows the theme and the open chat, the app does this on other threads.
    fn load_pictures(&mut self) {
        let pattern = Pattern::draw(self.app.is_dark(), SCALE);
        self.send(Message::Appearance(AppearanceMessage::Drawn(pattern)));

        for id in ["photo", "captioned"] {
            let file = std::fs::read(self.folder.join("made-up-photo.png")).unwrap();
            let place = PhotoPlace::Bubble {
                size: Some((1200, 800)),
                scale: SCALE,
                is_shaded: id == "photo",
                is_round: false,
            };
            let photo = Photo {
                picture: Some(picture::decode_photo(&file, place).unwrap()),
                state: PhotoState::Ready,
                motion: None,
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
            ("video", PhotoState::Ready),
            ("gif", PhotoState::TooBig(25_000_000)),
            ("note", PhotoState::Ready),
            ("loading", PhotoState::Loading(iced::Task::<()>::none().abortable().1)),
            ("too-big", PhotoState::TooBig(25_000_000)),
            ("failed", PhotoState::Failed),
        ] {
            let place = PhotoPlace::Bubble {
                size: Some((1200, 800)),
                scale: SCALE,
                is_shaded: !["failed", "gif", "note"].contains(&id),
                is_round: id == "note",
            };
            let blurred = picture::decode_thumbnail(thumbnail.get_ref(), place).unwrap();
            let photo = Photo {
                picture: Some(blurred),
                state,
                motion: None,
            };

            self.app.photos.insert(id.into(), photo);
        }

        for (id, state) in [
            ("voice", PhotoState::Ready),
            ("audio", PhotoState::Failed),
            ("document", PhotoState::Loading(iced::Task::<()>::none().abortable().1)),
        ] {
            let file = Photo {
                picture: None,
                state,
                motion: None,
            };

            self.app.photos.insert(id.into(), file);
        }

        self.app.stickers.insert("failed-sticker".into(), Sticker::Failed);
    }

    fn open(&mut self, chat: &str) {
        self.send(Message::Chat(ChatMessage::Open(chat.into())));

        let photo = std::fs::read(self.folder.join("made-up-photo.png")).unwrap();
        let picture = picture::decode_avatar(&photo).unwrap();
        self.app.own_id = Some("9@s.whatsapp.net".into());

        for id in ["9@s.whatsapp.net", "1@s.whatsapp.net"] {
            let ready = Avatar::Ready(picture.clone());
            self.app.avatars.insert(id.into(), ready);
        }

        self.app.own_username = Some("example".into());

        for id in ["photo", "captioned"] {
            let quoted = picture::decode_quoted(&photo, crate::app::QUOTE_PICTURE, 6.0, SCALE).unwrap();
            self.app.quote_pictures.insert(id.into(), Some(quoted));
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

    fn record(&mut self) {
        let mut samples = Vec::new();

        for place in 0..4 * 48_000 {
            let wave = (place as f32 / 9000.0).sin();
            samples.push(wave * wave * 0.3);
        }

        self.send(Message::Recording(RecordingMessage::Start));
        let number = self.app.recording_count;
        let recording = StartedRecording::new(Recording::made_up(&samples));
        self.send(Message::Recording(RecordingMessage::Started(number, Ok(recording))));
        assert!(self.app.new_voice.is_some());
    }

    // a video, a sound and a document on the page before sending
    fn add_files(&mut self) {
        crate::paths::create_data_dirs().unwrap();
        let document = self.folder.join("Route and packing list.pdf");
        std::fs::write(&document, [0; 5000]).unwrap();

        for path in [sample("clip.mp4"), sample("tone.mp3"), document] {
            let file = PictureSource::File(path);
            let chat = self.app.open_chat.as_ref().unwrap().id.clone();
            self.send(Message::Pictures(PicturesMessage::Add(chat, vec![file.clone()])));

            let number = self.app.picture_count;
            let ready = prepare_now(file);
            self.send(Message::Pictures(PicturesMessage::Prepared(number, ready)));
        }
    }

    fn open_video(&mut self) {
        self.send(Message::Viewer(ViewerMessage::Open("video".into())));
        let arrived = PhotoMessage::Arrived(Ok(()));
        self.send(Message::Viewer(ViewerMessage::Photo("video".into(), arrived)));

        let mut film = block_on(Film::open(sample("clip.mp4"), (640, 480), false)).unwrap();
        film.toggle();
        let opened = FilmMessage::Opened("video".into(), Ok(ReadyFilm::new(film)));
        self.send(Message::Viewer(ViewerMessage::Film(opened)));
    }

    // everything that opens from a message
    fn save_message_layers(&mut self, name: &str) {
        let members = ["Ana Example", "~Bima", "Citra Sample"].map(|name| Member {
            id: "1@s.whatsapp.net".into(),
            address: "1@lid".into(),
            name: name.into(),
            is_admin: true,
            is_me: false,
        });
        let group = Group {
            members: members.into(),
            i_am_admin: true,
            i_can_edit: true,
            description: Some("Where we go next, and who brings the ropes".into()),
            created_by: "Ana Example".into(),
            created_at: Some(1_700_000_000),
        };
        self.send(Message::GroupLoaded("100@g.us".into(), Ok(group)));

        let at = Anchor {
            point: Point::new(1200.0, 460.0),
            opens_left: true,
            opens_up: false,
        };
        self.send(Message::OpenMenu(Menu::Message("g11".into()), at));
        self.save(&format!("{name}-menu"), WIDE);

        for (place, x, y) in [
            ("below", 1100.0, 300.0),
            ("above", 1100.0, 720.0),
            ("beside", WIDE.width - 60.0, 500.0),
        ] {
            let pointer = Point::new(x, y);
            self.send(Message::OpenMenu(Menu::Message("g11".into()), pointer.into()));
            self.save(&format!("{name}-menu-{place}"), WIDE);
        }

        self.send(Message::OpenMenu(Menu::Message("g11".into()), at));

        for milliseconds in [15, 50, 129] {
            self.age = Some(Duration::from_millis(milliseconds));
            self.save(&format!("{name}-menu-after-{milliseconds}"), WIDE);
        }

        self.age = None;
        self.send(Message::CloseLayer);

        for id in ["g10", "a2", "g07", "waiting"] {
            self.send(Message::Hover(Some(bubble_id(id))));
            self.save(&format!("{name}-hover-{id}"), WIDE);
        }

        self.send(Message::OpenMenu(Menu::Message("a2".into()), Point::new(700.0, 100.0).into()));
        self.save(&format!("{name}-menu-other"), WIDE);
        self.send(Message::OpenMenu(Menu::React("g11".into()), at));
        self.save(&format!("{name}-emojis"), WIDE);
        self.send(Message::Emoji(EmojiMessage::Pick("🎉")));
        let above_field = Anchor {
            point: Point::new(570.0, 740.0),
            opens_left: false,
            opens_up: true,
        };
        self.send(Message::OpenMenu(Menu::Emojis, above_field));
        self.send(Message::Emoji(EmojiMessage::Search("cat".into())));
        self.send(Message::Emoji(EmojiMessage::ChooseTone));
        self.save(&format!("{name}-emojis-field"), WIDE);
        self.act("g06", MessageAction::ShowReactors(at));
        self.save(&format!("{name}-reactors"), WIDE);

        let file = PictureSource::File(self.folder.join("made-up-photo.png"));
        self.send(Message::Pictures(PicturesMessage::Add("100@g.us".into(), vec![file.clone(); 3])));

        for number in self.app.picture_count - 2..self.app.picture_count {
            let ready = prepare_now(file.clone());
            self.send(Message::Pictures(PicturesMessage::Prepared(number, ready)));
        }

        self.add_files();
        let count = self.app.picture_page().unwrap().pictures.len();

        self.send(Message::Pictures(PicturesMessage::Show(0)));
        self.save(&format!("{name}-pictures"), WIDE);
        self.send(Message::Pictures(PicturesMessage::Show(count - 3)));
        self.save(&format!("{name}-new-video"), WIDE);
        self.send(Message::Pictures(PicturesMessage::Show(count - 1)));
        self.save(&format!("{name}-new-document"), WIDE);
        self.send(Message::Pictures(PicturesMessage::Close));

        self.send(Message::Settings(SettingsMessage::Open));
        self.save(&format!("{name}-settings"), WIDE);
        self.send(Message::Settings(SettingsMessage::Show(SettingsPart::Chats)));
        self.save(&format!("{name}-settings-theme"), WIDE);
        self.send(Message::Settings(SettingsMessage::Show(SettingsPart::Profile)));
        self.send(Message::Profile(ProfileMessage::AboutLoaded(Ok(Some("Climbing".into())))));
        let username = Username { name: "example".into(), is_reserved: true };
        self.send(Message::Profile(ProfileMessage::UsernameLoaded(Ok(Some(username)))));
        self.save(&format!("{name}-settings-profile"), WIDE);
        self.send(Message::Profile(ProfileMessage::Edit(ProfileField::Name)));
        self.save(&format!("{name}-settings-edit"), WIDE);
        self.app.side = None;

        self.save_group_info(name);
        self.send(Message::OpenMenu(Menu::Chat("1@s.whatsapp.net".into()), Point::new(300.0, 300.0).into()));
        self.save(&format!("{name}-chat-menu"), WIDE);
        self.send(Message::OpenMenu(Menu::OpenChat("100@g.us".into()), Point::new(1450.0, 50.0).into()));
        self.save(&format!("{name}-open-chat-menu"), WIDE);
        self.send(Message::ActOnChat("100@g.us".into(), ChatAction::ChooseTimer));
        self.save(&format!("{name}-timer"), WIDE);
        self.send(Message::ActOnChat("100@g.us".into(), ChatAction::LeaveGroup));
        self.save(&format!("{name}-leave"), WIDE);
        self.send(Message::Escape);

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

        self.act("photo", MessageAction::Reply);
        self.save(&format!("{name}-reply"), WIDE);
        self.act("g11", MessageAction::Edit);
        self.save(&format!("{name}-edit"), WIDE);
        self.send(Message::Draft(DraftMessage::Stop));

        self.act("g10", MessageAction::Info);
        self.save(&format!("{name}-info"), WIDE);
        self.send(Message::HidePanel);

        self.act("a1", MessageAction::Select);
        let photo_row = self.app.message("photo").unwrap().row;
        self.send(Message::Select(SelectionMessage::Toggle(photo_row)));
        self.save(&format!("{name}-select"), WIDE);
        self.send(Message::Select(SelectionMessage::Stop));
    }

    // The search itself waits for a pause in typing, which nobody runs here.
    fn search(&mut self, chat: Option<&str>, text: &str) {
        let hits = self.store.search(text, chat, 50).unwrap();
        let typed = match chat {
            Some(_) => Message::Search(SearchMessage::InChat(text.into())),
            None => Message::Search(SearchMessage::All(text.into())),
        };

        self.send(typed);
        self.send(Message::Search(SearchMessage::Done(
            chat.map(str::to_string),
            text.into(),
            Ok(hits),
        )));
    }

    fn send(&mut self, message: Message) {
        drop(self.app.update(message));
    }

    // What iced does when something changed: the old state meets the new view.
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
        if std::env::var("WHATSUP_ONLY").is_ok_and(|wanted| !name.contains(&wanted)) {
            return;
        }

        self.send(Message::Window(window::Event::Resized(size)));
        self.load_pictures();

        let theme = self.app.theme();
        let mut renderer = new_renderer();

        let mut element = super::view(&self.app);
        let mut tree = Tree::new(&element);
        let limits = layout::Limits::new(Size::ZERO, size);
        let area = Rectangle::with_size(size);
        let mut pixels = Vec::new();
        let physical = Size::new((size.width * SCALE) as u32, (size.height * SCALE) as u32);

        let start = Instant::now();

        // a search scrolls in the first round and shows the place in the second
        for _ in 0..2 {
            let node = element
                .as_widget_mut()
                .layout(&mut tree, &renderer, &limits);

            // does nothing unless a search led to a message
            let mut next: Option<Box<dyn Operation<Message>>> =
                Some(Box::new(ScrollToMessage::default()));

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

            // buttons look switched off until the first event, and everything that moves gets there
            let age = self.age.unwrap_or(Duration::from_secs(2));

            for now in [start, start + age] {
                element.as_widget_mut().update(
                    &mut tree,
                    &Event::Window(window::Event::RedrawRequested(now)),
                    Layout::new(&node),
                    mouse::Cursor::Unavailable,
                    &renderer,
                    &mut clipboard::Null,
                    &mut Shell::new(&mut Vec::new()),
                    &area,
                );
            }

            let cursor = match self.pointer {
                Some(pointer) => mouse::Cursor::Available(pointer),
                None => mouse::Cursor::Unavailable,
            };

            // the second one comes after everything that moves or waits
            for _ in 0..if self.pointer.is_some() { 2 } else { 0 } {
                element.as_widget_mut().update(
                    &mut tree,
                    &Event::Window(window::Event::RedrawRequested(Instant::now())),
                    Layout::new(&node),
                    cursor,
                    &renderer,
                    &mut clipboard::Null,
                    &mut Shell::new(&mut Vec::new()),
                    &area,
                );
                std::thread::sleep(Duration::from_millis(450));
            }

            renderer.reset(area);
            element.as_widget().draw(
                &tree,
                &mut renderer,
                &theme,
                &Style {
                    text_color: style::colors(&theme).text,
                },
                Layout::new(&node),
                cursor,
                &area,
            );

            let overlay = element.as_widget_mut().overlay(
                &mut tree,
                Layout::new(&node),
                &renderer,
                &area,
                iced::Vector::ZERO,
            );

            if let Some(mut overlay) = overlay {
                let overlay = overlay.as_overlay_mut();
                let node = overlay.layout(&renderer, size);
                let style = Style {
                    text_color: style::colors(&theme).text,
                };

                renderer.with_layer(area, |renderer| {
                    overlay.draw(renderer, &theme, &style, Layout::new(&node), cursor);
                });
            }

            let background = style::colors(&theme).surface;
            pixels = renderer.screenshot(physical, SCALE, background);
        }

        RgbaImage::from_raw(physical.width, physical.height, pixels)
            .unwrap()
            .save(self.folder.join(format!("{name}.png")))
            .unwrap();
    }
}

// a chat that takes events like the window does
struct Pointed {
    preview: Preview,
    tree: Tree,
    renderer: Renderer,
    now: Instant,
    pointer: Point,
}

impl Pointed {
    // the messages the app got
    fn feed(&mut self, event: Event) -> Vec<Message> {
        let limits = layout::Limits::new(Size::ZERO, WIDE);
        let mut messages = Vec::new();
        let mut element = super::view(&self.preview.app);
        self.tree.diff(&element);
        let node = element.as_widget_mut().layout(&mut self.tree, &self.renderer, &limits);

        element.as_widget_mut().update(
            &mut self.tree,
            &event,
            Layout::new(&node),
            mouse::Cursor::Available(self.pointer),
            &self.renderer,
            &mut clipboard::Null,
            &mut Shell::new(&mut messages),
            &Rectangle::with_size(WIDE),
        );

        drop(element);

        for message in messages.clone() {
            self.preview.send(message);
        }

        messages
    }

    // and waits there for a moment
    fn point_at(&mut self, pointer: Point) {
        self.pointer = pointer;
        self.feed(Event::Mouse(mouse::Event::CursorMoved { position: pointer }));
        self.wait();
    }

    fn wait(&mut self) {
        for _ in 0..4 {
            self.now += Duration::from_millis(100);
            self.feed(Event::Window(window::Event::RedrawRequested(self.now)));
        }
    }

    fn hovered(&self) -> Option<&str> {
        self.preview.app.hovered_message().map(|message| message.id.as_str())
    }
}

#[test]
fn a_menu_opens_at_the_pointer_in_a_scrolled_chat() {
    let mut preview = Preview::new(std::env::temp_dir());
    preview.open("100@g.us");

    let mut chat = Pointed {
        preview,
        tree: Tree::empty(),
        renderer: new_renderer(),
        now: Instant::now(),
        pointer: Point::ORIGIN,
    };

    // the chat is open at its end, so all of it is moved up
    let pressed = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right));
    let menus = (340..740).step_by(20).filter_map(|y| {
        let pointer = Point::new(1430.0, y as f32);
        chat.point_at(pointer);

        let messages = chat.feed(pressed.clone());
        chat.preview.send(Message::CloseLayer);

        messages.into_iter().find_map(|message| match message {
            Message::OpenMenu(Menu::Message(_), at) => Some((pointer, at.point)),
            _ => None,
        })
    });
    let menus: Vec<(Point, Point)> = menus.collect();

    assert!(!menus.is_empty());

    for (pointer, opened_at) in menus {
        assert!(pointer.distance(opened_at) < 1.0, "{pointer} {opened_at}");
    }
}

#[test]
fn a_click_on_a_number_says_where_it_was() {
    let folder = std::env::temp_dir().join(format!("whatsup-rs-number-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut preview = Preview::new(folder);
    preview.open("5@s.whatsapp.net");

    let mut chat = Pointed {
        preview,
        tree: Tree::empty(),
        renderer: new_renderer(),
        now: Instant::now(),
        pointer: Point::ORIGIN,
    };
    // in the middle of the number, right of the mail address
    let x = 940.0;
    let mut clicked = Vec::new();

    for y in (100..740).step_by(8) {
        chat.point_at(Point::new(x, y as f32));
        clicked.extend(chat.feed(Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))));
        clicked.extend(chat.feed(Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))));

        let opened = clicked.iter().any(|message| matches!(message, Message::Number(NumberMessage::Open(_))));

        if opened {
            let place = clicked.iter().rev().find_map(|message| match message {
                Message::Number(NumberMessage::PressedAt(place)) => Some(*place),
                _ => None,
            });
            assert_eq!(place, Some(Point::new(x, y as f32)));

            return;
        }
    }

    panic!("the number was not found: {clicked:?}");
}

#[test]
fn the_bar_belongs_to_the_bubble_under_the_pointer() {
    let folder = std::env::temp_dir().join(format!("whatsup-rs-hover-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut preview = Preview::new(folder.clone());
    preview.open("100@g.us");

    let mut chat = Pointed {
        preview,
        tree: Tree::empty(),
        renderer: new_renderer(),
        now: Instant::now(),
        pointer: Point::ORIGIN,
    };

    // the last bubbles are mine, on the right above the field
    let x = 1430.0;
    let mut met: Vec<(String, f32)> = Vec::new();

    for y in (320..740).step_by(4) {
        chat.point_at(Point::new(x, 100.0));
        chat.point_at(Point::new(x, y as f32));

        if let Some(id) = chat.hovered() {
            met.push((id.into(), y as f32));
        }
    }

    met.dedup_by(|next, kept| next.0 == kept.0);
    assert_eq!(met.len(), 3, "{met:?}");

    // from the bubble up to the bar, which lies over the bubble before
    let (id, top) = met[met.len() - 1].clone();
    chat.point_at(Point::new(x, top));
    chat.point_at(Point::new(x, top - 15.0));
    assert_eq!(chat.hovered(), Some(id.as_str()));

    // buttons of the bar work, also the one that opens the menu
    let messages = chat.feed(Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)));
    assert!(messages.iter().any(|message| matches!(message, Message::OpenMenu(..))), "{messages:?}");
    assert_eq!(chat.hovered(), None);
    chat.feed(Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)));
    chat.preview.send(Message::CloseLayer);

    chat.point_at(Point::new(x, top));
    assert!(chat.hovered().is_some());
    chat.feed(Event::Mouse(mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
    }));
    assert_eq!(chat.hovered(), None);

    // next to every bubble, and outside of the chat
    chat.wait();
    chat.point_at(Point::new(x, top));
    chat.point_at(Point::new(200.0, top));
    assert_eq!(chat.hovered(), None);

    std::fs::remove_dir_all(folder).unwrap();
}

// what can be pressed in these bubbles still works with the bar there
#[test]
fn the_bar_leaves_sounds_and_videos_alone() {
    let folder = std::env::temp_dir().join(format!("whatsup-rs-sounds-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut preview = Preview::new(folder.clone());
    preview.open("10@s.whatsapp.net");
    preview.load_unfinished_photos();

    let mut chat = Pointed {
        preview,
        tree: Tree::empty(),
        renderer: new_renderer(),
        now: Instant::now(),
        pointer: Point::ORIGIN,
    };
    let is_for = |message: &Message, wanted: &str| match message {
        Message::Sound(SoundMessage::Press(id) | SoundMessage::Seek(id, _)) => id == wanted,
        Message::Viewer(ViewerMessage::Open(id)) => id == wanted,
        _ => false,
    };

    // the play button and the wave of the voice message, and the middle of the video
    for (wanted, x) in [("voice", 780.0), ("voice", 900.0), ("video", 820.0)] {
        // the video is further up
        if wanted == "video" {
            chat.point_at(Point::new(x, 400.0));
            chat.feed(Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Lines { x: 0.0, y: 50.0 },
            }));
        }

        let mut has_worked = false;
        let mut has_hovered = false;
        let mut has_menu = false;

        for y in (120..730).step_by(6) {
            chat.point_at(Point::new(200.0, 400.0));
            chat.point_at(Point::new(x, y as f32));

            if chat.hovered() != Some(wanted) {
                continue;
            }

            has_hovered = true;

            let menu = chat.feed(Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)));
            has_menu |= menu.iter().any(|message| matches!(message, Message::OpenMenu(..)));
            chat.feed(Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right)));
            chat.preview.send(Message::CloseLayer);
            chat.point_at(Point::new(x, y as f32));

            let mut messages = Vec::new();

            for event in [
                mouse::Event::ButtonPressed(mouse::Button::Left),
                mouse::Event::ButtonReleased(mouse::Button::Left),
            ] {
                messages.extend(chat.feed(Event::Mouse(event)));
            }

            has_worked |= messages.iter().any(|message| is_for(message, wanted));
            chat.preview.send(Message::Viewer(ViewerMessage::Close));
        }

        assert!(has_hovered, "no bar for {wanted}");
        assert!(has_menu, "no menu for {wanted}");
        assert!(has_worked, "{wanted} does not react at {x}");
    }

    std::fs::remove_dir_all(folder).unwrap();
}

// iced keeps the state of what was drawn before, and panics when it does not fit.
#[test]
fn messages_can_change_their_shape() {
    let folder = std::env::temp_dir().join(format!("whatsup-rs-shapes-{}", std::process::id()));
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
            motion: None,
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
        preview.send(Message::Chat(ChatMessage::Open("100@g.us".into())));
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
        Message::Hover(Some(bubble_id("g10"))),
        Message::Hover(Some(bubble_id("g13"))),
        Message::Hover(Some(bubble_id("a2"))),
        Message::OpenMenu(Menu::OpenChat("100@g.us".into()), Point::ORIGIN.into()),
        Message::OpenMenu(Menu::MuteTime("100@g.us".into()), Point::ORIGIN.into()),
        Message::ActOnChat("100@g.us".into(), ChatAction::ChooseTimer),
        Message::OpenMenu(Menu::Emojis, Point::ORIGIN.into()),
        Message::Emoji(EmojiMessage::ChooseTone),
        Message::Emoji(EmojiMessage::Search("cat".into())),
        Message::Emoji(EmojiMessage::Search("zzzz".into())),
        Message::OpenMenu(Menu::React("g11".into()), Point::ORIGIN.into()),
        Message::OpenMenu(Menu::Message("g11".into()), Point::ORIGIN.into()),
        Message::Act("g11".into(), MessageAction::Reply),
        Message::Act("g11".into(), MessageAction::Edit),
        Message::Draft(DraftMessage::Stop),
        Message::Pictures(PicturesMessage::Add("100@g.us".into(), vec![PictureSource::Bytes(Vec::new()); 2])),
        Message::Pictures(PicturesMessage::Remove(0)),
        Message::Pictures(PicturesMessage::Close),
        Message::Info(InfoMessage::Open("100@g.us".into())),
        Message::Info(InfoMessage::Open("1@s.whatsapp.net".into())),
        Message::Act("g10".into(), MessageAction::Info),
        Message::HidePanel,
        Message::Viewer(ViewerMessage::Open("photo".into())),
        Message::Viewer(ViewerMessage::Next),
        Message::Viewer(ViewerMessage::Close),
    ]
    .into_iter()
    .chain(side::steps())
    .chain(info::steps())
    .chain(lock::steps())
    {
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

    preview.open("10@s.whatsapp.net");
    preview.lay_out(&mut tree, &renderer);

    for message in [SoundMessage::Press("voice".into()), SoundMessage::ChangeSpeed] {
        preview.send(Message::Sound(message));
        preview.lay_out(&mut tree, &renderer);
    }

    // the bar for a sound of another chat
    for chat in ["1@s.whatsapp.net", "10@s.whatsapp.net"] {
        preview.open(chat);
        preview.lay_out(&mut tree, &renderer);
    }

    preview.send(Message::Sound(SoundMessage::Stop));
    preview.lay_out(&mut tree, &renderer);

    preview.record();
    preview.lay_out(&mut tree, &renderer);
    preview.send(Message::Escape);
    preview.lay_out(&mut tree, &renderer);

    preview.add_files();

    for place in 0..3 {
        preview.send(Message::Pictures(PicturesMessage::Show(place)));
        preview.lay_out(&mut tree, &renderer);
    }

    preview.send(Message::Pictures(PicturesMessage::Close));
    preview.open_video();
    preview.lay_out(&mut tree, &renderer);
    preview.send(Message::Escape);
    preview.lay_out(&mut tree, &renderer);

    let place = PhotoPlace::Bubble {
        size: Some((64, 48)),
        scale: SCALE,
        is_shaded: false,
        is_round: false,
    };
    let player = block_on(picture::play_gif(sample("clip.mp4"), place)).unwrap();
    let gif = Photo {
        picture: None,
        state: PhotoState::Ready,
        motion: Some(Arc::new(Mutex::new(player))),
    };
    preview.app.photos.insert("gif".into(), gif);
    preview.lay_out(&mut tree, &renderer);

    for (id, sender) in [("video", "10@s.whatsapp.net"), ("audio", "me"), ("document", "10@s.whatsapp.net")] {
        let failed = || Photo {
            picture: None,
            state: PhotoState::Failed,
            motion: None,
        };

        for state in [PhotoState::TooBig(1), PhotoState::Ready] {
            preview.app.photos.insert(id.into(), Photo { state, ..failed() });
            preview.lay_out(&mut tree, &renderer);
        }

        preview.app.photos.insert(id.into(), failed());
        preview.lay_out(&mut tree, &renderer);

        preview.store.delete_message("10@s.whatsapp.net", id, sender, sender == "me").unwrap();
        preview.send(Message::WhatsApp(Update::ChatsChanged));
        preview.lay_out(&mut tree, &renderer);
    }

    preview.open("1@s.whatsapp.net");
    preview.lay_out(&mut tree, &renderer);

    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
#[ignore = "writes pictures to look at, see the top of the file"]
fn preview() {
    let folder = PathBuf::from(std::env::var("WHATSUP_SHOTS").expect("set WHATSUP_SHOTS"));
    let mut preview = Preview::new(folder);

    for (name, mode) in [("dark", Mode::Dark), ("light", Mode::Light)] {
        preview.send(Message::Appearance(AppearanceMessage::System(mode)));
        preview.app.open_chat = None;
        preview.save(&format!("{name}-empty"), WIDE);
        preview.send(Message::Start(StartMessage::SendDocument));
        preview.save(&format!("{name}-empty-document"), WIDE);
        preview.send(Message::CloseLayer);

        preview.open("100@g.us");
        preview.save(&format!("{name}-chat"), WIDE);

        crate::app::show_waiting_call(&mut preview.app, "1@s.whatsapp.net");
        preview.save(&format!("{name}-call"), WIDE);
        preview.app.call = None;
        preview.save(&format!("{name}-tall"), Size::new(1100.0, 2600.0));

        preview.save_message_layers(name);
        preview.save_viewer(name);
        preview.save_contact_info(name);

        preview.open("2@s.whatsapp.net");
        preview.load_unfinished_photos();
        preview.save(&format!("{name}-unfinished"), Size::new(1100.0, 1600.0));
        preview.open("10@s.whatsapp.net");
        preview.load_unfinished_photos();
        preview.save(&format!("{name}-files"), Size::new(1100.0, 1900.0));

        for id in ["voice", "video"] {
            preview.send(Message::Hover(Some(bubble_id(id))));
            preview.save(&format!("{name}-hover-{id}"), WIDE);
        }

        preview.send(Message::Sound(SoundMessage::Press("voice".into())));
        preview.save(&format!("{name}-playing"), Size::new(1100.0, 1900.0));
        preview.record();
        preview.save(&format!("{name}-recording"), WIDE);
        preview.send(Message::Escape);
        preview.open_video();
        preview.save(&format!("{name}-film"), WIDE);
        preview.send(Message::Escape);
        preview.open("100@g.us");

        for has_left in [true, false] {
            preview.store.set_left("100@g.us", has_left).unwrap();
            preview.send(Message::WhatsApp(Update::ChatsChanged));

            if has_left {
                preview.save(&format!("{name}-left"), WIDE);
            }
        }

        preview.send(Message::Filter(Filter::Archived));
        preview.save(&format!("{name}-archive"), WIDE);
        preview.send(Message::ShowAllChats);

        preview.search(None, "ok");
        preview.send(Message::Search(SearchMessage::ShowInChat));
        preview.save(&format!("{name}-search"), WIDE);
        preview.search(Some("100@g.us"), "the");
        preview.send(Message::Search(SearchMessage::OpenHit("100@g.us".into(), "g04".into())));
        preview.save(&format!("{name}-found"), WIDE);
        preview.save(&format!("{name}-narrow"), Size::new(860.0, 700.0));
        preview.search(None, "zzz");
        preview.save(&format!("{name}-nothing"), WIDE);
        preview.send(Message::Escape);
        preview.send(Message::Escape);
        preview.send(Message::Search(SearchMessage::HideTint("g04".into())));

        preview.send(Message::Finished(Err("Could not send the reaction".into())));
        preview.save(&format!("{name}-toast"), WIDE);
        preview.app.toast = None;

        for (reason, shot) in [
            (StopReason::LoggedOut, "stopped"),
            (StopReason::CodeExpired, "expired"),
        ] {
            preview.app.screen = Screen::Stopped(reason);
            preview.save(&format!("{name}-{shot}"), Size::new(900.0, 600.0));
        }

        preview.app.screen = Screen::Chats;
        preview.save_side(name);
        preview.save_lock(name);
        preview.save_first_load(name);
    }
}

#[test]
#[ignore = "draws the pictures of the readme again, into WHATSUP_SHOTS"]
fn readme_pictures() {
    let folder = PathBuf::from(std::env::var("WHATSUP_SHOTS").expect("set WHATSUP_SHOTS"));
    showcase::draw_mountains(&folder.join("made-up-photo.png"), 1200, 800);

    let mut preview = Preview::with_store(folder, showcase::showcase_store());
    preview.app.connection = Connection::Online;

    for (name, mode) in [("dark", Mode::Dark), ("light", Mode::Light)] {
        preview.send(Message::Appearance(AppearanceMessage::System(mode)));
        preview.open(showcase::GROUP);

        for (id, top, bottom) in showcase::PORTRAITS {
            let portrait = picture::decode_avatar(&showcase::draw_portrait(top, bottom)).unwrap();
            preview.app.avatars.insert(id.into(), Avatar::Ready(portrait));
        }

        let voice = Photo {
            picture: None,
            state: PhotoState::Ready,
            motion: None,
        };
        preview.app.photos.insert("voice".into(), voice);
        preview.app.toast = None;
        preview.save(name, WIDE);
    }
}
