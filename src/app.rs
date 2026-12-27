mod activity;
mod appearance;
mod avatars;
mod blocking;
mod call;
mod calls;
mod chat;
mod chat_menu;
mod chat_selection;
mod contact_form;
mod deletion;
mod desktop;
mod draft;
mod emojis;
mod expiry;
mod export;
mod file_window;
mod files;
mod filter;
mod first_load;
mod focus;
mod forward;
mod group;
mod history;
mod hover;
mod info;
mod layers;
mod links;
mod lock;
mod message_menu;
mod new_chat;
mod new_group;
mod notifications;
mod numbers;
mod outbox;
mod place;
mod profile;
mod quotes;
mod panel;
mod photos;
mod pictures;
mod search;
mod shortcuts;
mod side;
mod selection;
mod recording;
mod session;
mod settings;
mod sound;
mod start;
mod stickers;
mod toast;
mod viewer;
mod window_events;
mod words;

pub use activity::ActivityMessage;
pub use appearance::AppearanceMessage;
pub use avatars::{Avatar, AvatarMessage};
pub use blocking::BlockingMessage;
#[cfg(test)]
pub use call::tests::show_waiting_call;
pub use call::{Call, CallMessage, CallStage};
pub use chat::{ChatMessage, OpenChat, ScrollPlace};
pub use chat_menu::{
    ChatAction, MUTE_TIMES, TIMERS, block_action, favorite_action, last_actions, row_actions,
};
pub use chat_selection::ChatSelectionMessage;
pub use contact_form::{ContactForm, ContactMessage, FIRST_NAME};
pub use deletion::DeletionMessage;
pub use draft::{Draft, DraftMessage, Purpose};
pub use emojis::{
    EMOJI_GRID, EMOJI_GRID_HEIGHT, EMOJI_ROW_HEIGHT, EMOJI_SEARCH, EMOJIS_PER_ROW, EmojiMessage,
    EmojiPage, EmojiPicker, SKIN_TONES, read_emoji_key,
};
pub use filter::Filter;
pub use forward::{ForwardDialog, ForwardMessage, MOST_CHATS};
pub use calls::{CallGroup, CALLS_SEARCH, CallsMessage, CallsPage, NewCallDialog, PersonFor};
pub use numbers::NumberMessage;
pub use words::{Block, BlockKind, Part, parse_words, plain_words};
pub use start::StartMessage;
pub use group::GroupAction;
pub use history::OlderMessages;
pub use hover::bubble_id;
pub use info::{
    INFO_FIELD, Info, InfoEdit, InfoField, InfoMessage, InfoPage, MEMBER_SEARCH, SharedPage, TILE,
};
pub use layers::{Anchor, Dialog, Layer, Menu, open_menu, open_menu_to};
#[cfg(test)]
pub use message_menu::tests::message as made_up_message;
pub use lock::{LOCK_FIELD, LOCK_TIMES, Lock, LockForm, LockMessage, NEW_PASSWORD};
pub use links::{Reach, site_of, split_links};
pub use message_menu::{MessageAction, actions_for, can_be_answered};
pub use new_chat::{NEW_CHAT_SEARCH, NUMBER_FIELD, NewChat, NewChatMessage, sections};
pub use new_group::{GROUP_NAME, GROUP_SEARCH, GroupDetails, NewGroup, NewGroupMessage};
pub use outbox::OutboxMessage;
pub use panel::Panel;
pub use files::title;
pub use photos::{Photo, PhotoMessage, PhotoState};
pub use pictures::{CAPTION, NewPicture, PicturePage, PicturesMessage, ReadyPicture};
#[cfg(test)]
pub use pictures::prepare_now;
pub use search::{CHAT_SEARCH, JUMP_TARGET, Search, SearchMessage};
#[cfg(test)]
pub use search::ScrollToMessage;
pub use quotes::{QUOTE_PICTURE, QuoteMessage};
pub use profile::{PROFILE_FIELD, Profile, ProfileField, ProfileMessage};
pub use settings::{SETTINGS_SEARCH, Settings, SettingsMessage, SettingsPart, choose_theme};
pub use shortcuts::{ALL_SHORTCUTS, Shortcut};
pub use side::SidePage;
pub use selection::{Selection, SelectionMessage};
pub use recording::{NewVoice, RecordingMessage};
#[cfg(test)]
pub use recording::StartedRecording;
pub use session::{Connection, Screen};
pub use sound::{PlayingSound, SoundMessage};
pub use stickers::{Sticker, StickerMessage};
pub use toast::Toast;
#[cfg(test)]
pub use viewer::ReadyFilm;
pub use viewer::{FilmMessage, MOST_THUMBNAILS, OpenFilm, THUMBNAIL_SIDE, Viewer, ViewerMessage, Zoom};
pub use window_events::read_event;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use iced::advanced::widget::Id;
use iced::keyboard::Modifiers;
use iced::widget::image::Handle;
use iced::widget::operation;
use iced::{Point, Size, Subscription, Task, stream, window};
use tokio::sync::mpsc;
use whatsapp_rust::Client;

use self::activity::Activities;
use self::appearance::{Appearance, ask_for_theme};
use self::deletion::PendingDeletion;
use self::first_load::FirstLoad;
use self::history::HistoryRequests;
use self::outbox::Outbox;
use crate::desktop::{Arrival, Desktop};
use crate::notification::{Notifier, Press};
use crate::store::{Chat, Store};
use crate::whatsapp::{self, Command, Group, Update};

pub const MESSAGE_LIST: &str = "messages";
// above the first and below the last message
pub const LIST_PADDING: f32 = 8.0;
pub const COMPOSER: &str = "composer";
pub const SEARCH: &str = "search";
pub const FORWARD_SEARCH: &str = "forward search";

pub const WINDOW_SIZE: Size = Size::new(1280.0, 800.0);

const WAITING_UPDATES: usize = 256;

pub struct App {
    store: Arc<Store>,
    client: Option<Arc<Client>>,
    commands: Option<mpsc::Sender<Command>>,

    pub screen: Screen,
    pub connection: Connection,
    pub toast: Option<Toast>,
    pub call: Option<Call>,
    // since the page with the calls was open
    pub missed_calls: u32,
    // someone closed the line about it
    pub hides_notification_hint: bool,
    // where a phone number in a bubble was clicked
    pressed_at: Point,
    call_count: u64,
    pub layer: Option<Layer>,
    // what it shows while the layer with it is open
    pub emoji_picker: EmojiPicker,
    // below a dialog that was opened from it
    pub viewer: Option<Viewer>,
    // 0 to 1, stays the same for the next video
    pub films_are_silent: bool,
    // a video covers the whole screen
    pub is_fullscreen: bool,
    pending_deletion: Option<PendingDeletion>,
    // the keys that are held down
    modifiers: Modifiers,

    pub chats: Vec<Chat>,
    pub search: Search,
    // none while the list of chats is there
    pub side: Option<SidePage>,
    pub panel: Option<Panel>,
    // id of the message a search led to, tinted for a moment
    pub found: Option<String>,
    pub filter: Filter,
    // none when no marks can be set in the list
    pub chat_selection: Option<BTreeSet<String>>,
    pub open_chat: Option<OpenChat>,
    // kept per chat, so switching away does not lose a half-written message
    drafts: HashMap<String, Draft>,
    // none unless a voice message is recorded
    pub new_voice: Option<NewVoice>,
    // the number of the last one
    pub recording_count: u64,
    // none while it is quiet
    pub sound: Option<PlayingSound>,
    // of voice messages, it stays until the app ends
    pub sound_speed: f32,
    // by message id, only for the open chat
    pub stickers: HashMap<String, Sticker>,
    // by message id, only for the open chat
    pub photos: HashMap<String, Photo>,
    // by the id of the message that is answered, none when there is no picture of it
    pub quote_pictures: HashMap<String, Option<Handle>>,
    // by chat or contact id
    pub avatars: HashMap<String, Avatar>,
    // asked for while offline
    waiting_avatars: HashSet<String>,
    pub own_id: Option<String>,
    // without the @
    pub own_username: Option<String>,
    // by contact id, none until whatsapp told
    blocked: Option<HashSet<String>>,
    activities: Activities,
    outbox: Outbox,
    // how many were ever added, each gets a number of its own
    pub picture_count: u64,
    history_requests: HistoryRequests,
    // none once the chats are there
    pub first_load: Option<FirstLoad>,

    pub appearance: Appearance,
    pub window_width: f32,
    window_is_focused: bool,
    // something that can be sent lies over the window, held by the pointer
    pub files_are_hovered: bool,
    // none until the window is open
    desktop: Option<Desktop>,
    notifier: Notifier,
    // each has a notification on screen, or had one that was closed there
    notified_chats: HashSet<String>,
    pub has_notifications: bool,
    pub lock: Lock,
}

#[derive(Debug, Clone)]
pub enum Message {
    WhatsApp(Update),
    Window(window::Event),
    ModifiersChanged(Modifiers),
    WindowOpened(window::Id),
    // pasted or dropped, but not text
    Arrived(Arrival),
    Paste,
    NotificationPressed(Press),
    Appearance(AppearanceMessage),
    LinkAgain,
    Restart,

    Search(SearchMessage),
    Filter(Filter),
    ShowAllChats,
    Chat(ChatMessage),
    Call(CallMessage),
    // the id of a request, the phone took too long
    HistoryUnanswered(String),
    HistoryIsQuiet(u64),
    RemoveExpired,
    GroupLoaded(String, Result<Group, String>),
    GroupChanged(String, Result<(), String>),

    Activity(ActivityMessage),
    // the id of a chat
    ActOnChat(String, ChatAction),
    ActOnGroup(GroupAction),
    NewChat(NewChatMessage),
    Settings(SettingsMessage),
    Profile(ProfileMessage),
    OwnUsername(Option<String>),
    Lock(LockMessage),
    NewGroup(NewGroupMessage),
    Contact(ContactMessage),
    // one step back to the list of chats
    LeaveSidePage,
    SelectChats(ChatSelectionMessage),
    MarkAllRead,
    // the chat with someone from a group
    OpenPerson(String),
    // the id of someone whose number goes to other chats
    ShareContact(String),
    AskLogOut,
    Info(InfoMessage),
    Blocking(BlockingMessage),

    // the id of a message in the open chat
    Act(String, MessageAction),
    Select(SelectionMessage),
    Delete(DeletionMessage),
    Forward(ForwardMessage),
    Start(StartMessage),
    Calls(CallsMessage),
    Draft(DraftMessage),
    Emoji(EmojiMessage),
    Pictures(PicturesMessage),
    Outbox(OutboxMessage),

    // the id of a message in the open chat
    Sticker(String, StickerMessage),
    Sound(SoundMessage),
    Recording(RecordingMessage),
    Photo(String, PhotoMessage),
    Quote(QuoteMessage),
    Viewer(ViewerMessage),
    // the id of a chat or contact
    Avatar(String, AvatarMessage),
    // asks where a copy of this file goes
    // where it is, and the name to offer
    SaveCopy(PathBuf, String),
    OpenFile(String),

    // the bubble under the pointer
    Hover(Option<Id>),
    OpenMenu(Menu, Anchor),
    CloseLayer,
    OpenLink(String),
    OpenMail(String),
    Number(NumberMessage),
    // the id of a message that is too long to be shown at once
    ReadMore(String),
    HidePanel,
    Escape,
    Focus(&'static str),
    Toast(String),
    CheckToast(Instant),

    // for a task that ends without a result
    Nothing,
    // refresh from the store, show the error if there is one
    Finished(Result<(), String>),
}

impl Message {
    // keys, and what is pasted or dropped. everything else needs a button that can be seen
    fn comes_from_the_window(&self) -> bool {
        matches!(
            self,
            Message::Escape
                | Message::Paste
                | Message::Arrived(_)
                | Message::NewChat(NewChatMessage::Open)
                | Message::NewGroup(NewGroupMessage::Open)
                | Message::Search(SearchMessage::ShowAll | SearchMessage::ShowInChat)
        )
    }
}

impl App {
    pub fn new(store: Arc<Store>) -> (Self, Task<Message>) {
        let (notifier, presses) = Notifier::start();
        let mut app = Self {
            store: store.clone(),
            client: None,
            commands: None,
            screen: Screen::Waiting,
            connection: Connection::Connecting,
            toast: None,
            call: None,
            missed_calls: 0,
            hides_notification_hint: false,
            pressed_at: Point::ORIGIN,
            call_count: 0,
            layer: None,
            emoji_picker: EmojiPicker::default(),
            viewer: None,
            films_are_silent: false,
            is_fullscreen: false,
            pending_deletion: None,
            modifiers: Modifiers::default(),
            chats: Vec::new(),
            search: Search::default(),
            side: None,
            panel: None,
            found: None,
            filter: Filter::All,
            chat_selection: None,
            open_chat: None,
            drafts: HashMap::new(),
            new_voice: None,
            recording_count: 0,
            sound: None,
            sound_speed: 1.0,
            stickers: HashMap::new(),
            photos: HashMap::new(),
            quote_pictures: HashMap::new(),
            avatars: HashMap::new(),
            waiting_avatars: HashSet::new(),
            own_id: None,
            own_username: None,
            blocked: None,
            activities: Activities::default(),
            outbox: Outbox::default(),
            picture_count: 0,
            history_requests: HistoryRequests::default(),
            first_load: None,
            appearance: Appearance::load(&store),
            window_width: WINDOW_SIZE.width,
            // the first event says so when it is
            window_is_focused: false,
            files_are_hovered: false,
            desktop: None,
            notifier,
            notified_chats: HashSet::new(),
            has_notifications: settings::reads_notifications(&store),
            lock: Lock::load(&store),
        };

        app.remove_expired();
        app.reload();

        // chats from last time are readable before the connection is up
        if !app.chats.is_empty() {
            app.screen = Screen::Chats;
        }

        let updates = stream::channel(WAITING_UPDATES, async move |sender| {
            whatsapp::run(store, sender).await;
        });

        let start = Task::batch([
            Task::run(updates, Message::WhatsApp),
            ask_for_theme(),
            presses.map(Message::NotificationPressed),
            place::go_back(),
            app.focus_typing_place(),
        ]);

        (app, start)
    }

    pub fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            appearance::watch_theme(),
            expiry::watch_expiry(),
            self.watch_toast(),
            self.watch_sound(),
            self.watch_recording(),
            self.watch_film(),
            self.watch_call(),
            self.watch_lock(),
        ])
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let typing_place = self.typing_place();
        let task = self.route(message);
        self.stop_hidden_recording();

        // the pointer is somewhere else when they are gone
        if !self.can_hover() {
            self.hover(None);
        }

        let pause = self.follow_own_activity();

        // first, the message itself can want another field
        let task = self.follow_typing_place(typing_place).chain(task);

        Task::batch([task, pause])
    }

    fn route(&mut self, message: Message) -> Task<Message> {
        if self.lock.is_closed && message.comes_from_the_window() {
            // the question whether to log out
            self.layer = None;

            return Task::none();
        }

        match message {
            Message::WhatsApp(update) => return self.apply(update),
            Message::Window(event) => return self.handle_window(event),
            Message::ModifiersChanged(modifiers) => self.modifiers = modifiers,
            Message::WindowOpened(id) => return self.watch_arrivals(id),
            Message::Arrived(arrival) => return self.receive_arrival(arrival),
            Message::NotificationPressed(press) => return self.open_notified(press),
            Message::Paste => return self.paste(),
            Message::Appearance(message) => return self.update_appearance(message),
            Message::LinkAgain => self.start_over(Command::LinkAgain),
            Message::Restart => self.start_over(Command::Restart),

            Message::Search(message) => return self.update_search(message),
            Message::Filter(filter) => self.choose_filter(filter),
            Message::ShowAllChats => return self.show_all_chats(),
            Message::Chat(message) => return self.update_chat(message),
            Message::Call(message) => return self.update_call(message),
            Message::HistoryUnanswered(id) => self.give_up_history_request(&id),
            Message::HistoryIsQuiet(step) => return self.finish_first_load(step),
            Message::RemoveExpired => self.remove_expired(),
            Message::GroupLoaded(id, result) => self.finish_group_load(&id, result),
            Message::GroupChanged(id, result) => return self.finish_group_change(&id, result),

            Message::ActOnChat(id, action) => return self.act_on_chat(id, action),
            Message::ActOnGroup(action) => return self.act_on_group(action),
            Message::ShareContact(id) => self.share_contact(&id),
            Message::OpenPerson(id) => return self.open_person(id),
            Message::Activity(message) => self.update_activities(message),
            Message::NewChat(message) => return self.update_new_chat(message),
            Message::Settings(message) => return self.update_settings(message),
            Message::OwnUsername(name) => self.own_username = name,
            Message::Profile(message) => return self.update_profile(message),
            Message::Lock(message) => return self.update_lock(message),
            Message::NewGroup(message) => return self.update_new_group(message),
            Message::Contact(message) => return self.update_contact(message),
            Message::LeaveSidePage => {
                self.leave_side_page();
            }
            Message::SelectChats(message) => return self.update_chat_selection(message),
            Message::MarkAllRead => return self.mark_all_read(),
            Message::AskLogOut => self.layer = Some(Layer::Dialog(Dialog::LogOut)),
            Message::Info(message) => return self.update_info(message),
            Message::Blocking(message) => self.update_blocking(message),

            Message::Act(id, action) => return self.act_on_message(id, action),
            Message::Select(message) => return self.update_selection(message),
            Message::Delete(message) => return self.update_deletion(message),
            Message::Forward(message) => return self.update_forward(message),
            Message::Start(message) => return self.update_start(message),
            Message::Calls(message) => return self.update_calls(message),
            Message::Draft(message) => return self.update_draft(message),
            Message::Emoji(message) => return self.update_emojis(message),
            Message::Pictures(message) => return self.update_pictures(message),
            Message::Outbox(message) => return self.update_outbox(message),

            Message::Sticker(id, message) => return self.update_sticker(id, message),
            Message::Recording(message) => return self.update_recording(message),
            Message::Sound(message) => return self.update_sound(message),
            Message::Quote(message) => return self.update_quote(message),
            Message::Photo(id, message) => return self.update_photo(id, message),
            Message::Viewer(message) => return self.update_viewer(message),
            Message::Avatar(id, message) => return self.update_avatar(id, message),
            Message::SaveCopy(path, name) => return file_window::save_copy(path, name),
            Message::OpenFile(id) => return self.open_file(&id),

            Message::Hover(bubble) => self.hover(bubble),
            Message::OpenMenu(menu, at) => self.open_menu(menu, at),
            Message::CloseLayer => self.layer = None,
            Message::OpenMail(address) => return links::open_mail(&address),
            Message::Number(message) => return self.update_number(message),
            Message::ReadMore(id) => {
                if let Some(chat) = &mut self.open_chat {
                    *chat.unfolded.entry(id).or_default() += 1;
                }
            }
            Message::OpenLink(address) => return links::open_link(address),
            Message::HidePanel => self.panel = None,
            Message::Escape => return self.step_back(),
            Message::Focus(field) => return operation::focus(field),
            Message::Toast(text) => self.show_toast(text),
            Message::CheckToast(now) => {
                self.hide_old_toast(now);

                return self.delete_when_due(now);
            }

            Message::Nothing => {}
            Message::Finished(result) => {
                if let Err(error) = result {
                    self.show_toast(error);
                }

                self.reload();
            }
        }

        Task::none()
    }

    fn reload(&mut self) {
        if let Err(error) = self.reload_from_store() {
            self.show_failure("Could not read the chats", error);
        }
    }

    fn reload_from_store(&mut self) -> rusqlite::Result<()> {
        self.chats = self.store.chats()?;
        self.close_read_notifications();

        self.reload_calls()?;
        self.reload_side_page()?;
        self.reload_panel()?;
        self.reload_viewer()?;
        self.drop_deleted_sound()?;

        self.reload_open_chat()
    }
}
