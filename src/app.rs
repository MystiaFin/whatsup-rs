mod avatars;
mod deletion;
mod draft;
mod expiry;
mod file_window;
mod filter;
mod first_load;
mod forward;
mod group;
mod history;
mod layers;
mod message_menu;
mod panel;
mod photos;
mod search;
mod selection;
mod stickers;
mod toast;
mod viewer;

pub use avatars::Avatar;
pub use deletion::DeletionMessage;
pub use draft::{Draft, Purpose};
pub use filter::Filter;
pub use forward::{ForwardDialog, ForwardMessage, MOST_CHATS};
pub use layers::{Dialog, Layer, Menu, open_menu};
#[cfg(test)]
pub use message_menu::tests::message as made_up_message;
pub use message_menu::{MessageAction, actions_for, can_be_answered};
pub use panel::Panel;
pub use photos::{Photo, PhotoMessage, PhotoState};
pub use search::{CHAT_SEARCH, FOUND_MESSAGE, Search};
#[cfg(test)]
pub use search::ScrollToFound;
pub use selection::{Selection, SelectionMessage};
pub use stickers::Sticker;
pub use toast::Toast;
pub use viewer::{MOST_THUMBNAILS, THUMBNAIL_SIDE, Viewer, ViewerMessage, Zoom};

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use iced::keyboard::{self, Key, Modifiers, key};
use iced::widget::{operation, qr_code, scrollable, text_editor};
use iced::theme::Mode;
use iced::{Event, Point, Size, Subscription, Task, Theme, stream, system, window};
use tokio::sync::mpsc;
use whatsapp_rust::Client;

use self::deletion::PendingDeletion;
use self::first_load::FirstLoad;
use self::history::HistoryRequests;
pub use self::history::OlderMessages;

use crate::notification;
use crate::store::{self, Chat, Hit, PinnedMessage, Store, THEME};
use crate::view::style;
use crate::view::wallpaper::Pattern;
use crate::whatsapp::{self, CachedAvatar, Command, FetchedAvatar, Group, Incoming, MediaProblem, StopReason, Update};

pub const MESSAGE_LIST: &str = "messages";
pub const COMPOSER: &str = "composer";
pub const SEARCH: &str = "search";

pub const WINDOW_SIZE: Size = Size::new(1280.0, 800.0);

const PAGE_SIZE: u32 = 100;
/// this close to the end the newest message is on screen
const NEAR_END: f32 = 20.0;
const WAITING_UPDATES: usize = 256;

pub struct App {
    store: Arc<Store>,
    client: Option<Arc<Client>>,
    commands: Option<mpsc::Sender<Command>>,

    pub screen: Screen,
    pub connection: Connection,
    pub toast: Option<Toast>,
    pub layer: Option<Layer>,
    // below a dialog that was opened from it
    pub viewer: Option<Viewer>,
    pending_deletion: Option<PendingDeletion>,
    // the keys that are held down
    modifiers: Modifiers,

    pub chats: Vec<Chat>,
    pub search: Search,
    pub panel: Option<Panel>,
    /// id of the message a search led to, tinted for a moment
    pub found: Option<String>,
    pub filter: Filter,
    pub open_chat: Option<OpenChat>,
    /// kept per chat, so switching away does not lose a half-written message
    drafts: HashMap<String, Draft>,
    /// by message id, only for the open chat
    pub stickers: HashMap<String, Sticker>,
    /// by message id, only for the open chat
    pub photos: HashMap<String, Photo>,
    /// by chat or contact id
    pub avatars: HashMap<String, Avatar>,
    /// asked for while offline
    waiting_avatars: HashSet<String>,
    pub own_id: Option<String>,
    history_requests: HistoryRequests,
    // none once the chats are there
    pub first_load: Option<FirstLoad>,

    /// None follows the desktop
    chosen_theme: Option<Mode>,
    system_theme: Mode,
    pub window_width: f32,
    /// pixels of the screen per logical one
    scale: f32,
    /// None until it is drawn in the colours of the theme
    pub wallpaper: Option<Pattern>,
    window_is_focused: bool,
}

pub enum Screen {
    Waiting,
    QrCode(qr_code::Data),
    Stopped(StopReason),
    Chats,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Connection {
    Connecting,
    Syncing,
    Online,
    Offline,
}

pub struct OpenChat {
    pub id: String,
    pub name: String,
    pub is_group: bool,
    pub messages: Vec<store::Message>,
    pub has_older: bool,
    limit: u32,
    /// row of the last message shown, None shows everything up to the newest
    pub until: Option<i64>,
    /// false while the newest message is out of sight, then nothing counts as read
    pub sees_newest: bool,
    // newest pin first
    pub pinned: Vec<PinnedMessage>,
    // counts the clicks on the bar of pinned messages
    pub shown_pin: usize,
    // none when no marks can be set
    pub selection: Option<Selection>,
    // none for one person, and until the server answered
    pub group: Option<Group>,
    /// the list has not moved to the found message yet, its position means nothing
    is_jumping: bool,
}

#[derive(Debug, Clone)]
pub enum Message {
    WhatsApp(Update),
    Window(window::Event),
    SystemTheme(Mode),
    SwitchTheme,
    Rescaled(f32),
    WallpaperDrawn(Pattern),

    Search(String),
    Focus(&'static str),
    ShowChatSearch,
    HidePanel,
    SearchChat(String),
    /// the chat, None for all of them, the text and what was found
    SearchDone(Option<String>, String, Result<Vec<Hit>, String>),
    /// chat and message id
    OpenHit(String, String),
    HideTint(String),
    ShowPinned,
    Escape,
    Filter(Filter),
    ShowAllChats,
    OpenChat(String),
    LoadOlder,
    LoadNewer,
    ShowNewest,
    /// how far the message list is from its end
    Scrolled(f32),
    Jumped(f32),
    LinkAgain,
    Restart,
    CheckToast(Instant),
    RemoveExpired,
    /// id of the request, the phone took too long
    HistoryUnanswered(String),
    HistoryIsQuiet(u64),

    OpenMenu(Menu, Point),
    CloseLayer,
    ModifiersChanged(Modifiers),
    // the id of a message in the open chat
    Act(String, MessageAction),
    Select(SelectionMessage),
    Delete(DeletionMessage),
    Forward(ForwardMessage),
    GroupLoaded(String, Result<Group, String>),
    Toast(String),

    Edit(text_editor::Action),
    StopAnswering,
    Send,
    PickImage,
    ImagePicked(PathBuf),
    // asks where a copy of this file goes
    SaveCopy(PathBuf),
    // for a task that ends without a result
    Nothing,
    ShowSticker(String),
    HideSticker(String),
    RetrySticker(String),
    StickerLoaded(String, Result<Sticker, MediaProblem>),

    // the id of a message in the open chat
    Photo(String, PhotoMessage),
    Viewer(ViewerMessage),

    ShowAvatar(String),
    AvatarLoaded(String, CachedAvatar),
    AvatarFetched(String, Result<FetchedAvatar, String>),
    RetryAvatar(String),

    /// refresh from the store, show the error if there is one
    Finished(Result<(), String>),
}

impl App {
    pub fn new(store: Arc<Store>) -> (Self, Task<Message>) {
        if let Err(error) = store.fail_unfinished_sends() {
            log::error!("failed to clean up unfinished sends: {error}");
        }

        let mut app = Self {
            store: store.clone(),
            client: None,
            commands: None,
            screen: Screen::Waiting,
            connection: Connection::Connecting,
            toast: None,
            layer: None,
            viewer: None,
            pending_deletion: None,
            modifiers: Modifiers::default(),
            chats: Vec::new(),
            search: Search::default(),
            panel: None,
            found: None,
            filter: Filter::All,
            open_chat: None,
            drafts: HashMap::new(),
            stickers: HashMap::new(),
            photos: HashMap::new(),
            avatars: HashMap::new(),
            waiting_avatars: HashSet::new(),
            own_id: None,
            history_requests: HistoryRequests::default(),
            first_load: None,
            chosen_theme: None,
            system_theme: Mode::None,
            window_width: WINDOW_SIZE.width,
            scale: 1.0,
            wallpaper: None,
            // the first event says so when it is
            window_is_focused: false,
        };

        match store.setting(THEME) {
            Ok(name) => app.chosen_theme = name.as_deref().and_then(read_theme),
            Err(error) => log::error!("failed to read the theme: {error}"),
        }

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
            system::theme().map(Message::SystemTheme),
        ]);

        (app, start)
    }

    pub fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            system::theme_changes().map(Message::SystemTheme),
            expiry::watch_expiry(),
            self.watch_toast(),
        ])
    }

    pub fn theme(&self) -> Theme {
        style::theme(self.is_dark())
    }

    /// Dark unless the user or the desktop says otherwise.
    pub fn is_dark(&self) -> bool {
        self.chosen_theme.unwrap_or(self.system_theme) != Mode::Light
    }

    fn switch_theme(&mut self) {
        let (mode, name) = if self.is_dark() {
            (Mode::Light, "light")
        } else {
            (Mode::Dark, "dark")
        };

        self.chosen_theme = Some(mode);

        if let Err(error) = self.store.set_setting(THEME, name) {
            self.show_toast(format!("Could not save the theme: {error}"));
        }
    }

    fn draw_wallpaper(&mut self) -> Task<Message> {
        let (is_dark, scale) = (self.is_dark(), self.scale);

        let fits = |pattern: &Pattern| pattern.fits(is_dark, scale);

        if self.wallpaper.as_ref().is_some_and(fits) {
            return Task::none();
        }

        self.wallpaper = None;

        let draw = async move {
            tokio::task::spawn_blocking(move || Pattern::draw(is_dark, scale))
                .await
                .ok()
        };

        Task::future(draw).and_then(|pattern| Task::done(Message::WallpaperDrawn(pattern)))
    }

    pub fn is_online(&self) -> bool {
        matches!(self.connection, Connection::Online | Connection::Syncing)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::WhatsApp(update) => return self.apply(update),
            Message::Window(event) => return self.handle_window(event),
            Message::SystemTheme(mode) => {
                self.system_theme = mode;

                return self.draw_wallpaper();
            }
            Message::SwitchTheme => {
                self.switch_theme();

                return self.draw_wallpaper();
            }
            Message::Rescaled(scale) => {
                self.scale = scale;
                // they come back with the right number of pixels
                self.photos.clear();

                return self.draw_wallpaper();
            }
            Message::WallpaperDrawn(pattern) => {
                // the theme can be a different one by now
                if pattern.fits(self.is_dark(), self.scale) {
                    self.wallpaper = Some(pattern);
                }
            }

            Message::Search(text) => return self.search_all(text),
            Message::Focus(field) => return operation::focus(field),
            Message::ShowChatSearch => return self.show_chat_search(),
            Message::HidePanel => self.panel = None,
            Message::SearchChat(text) => return self.search_chat(text),
            Message::SearchDone(chat, text, result) => self.finish_search(chat, text, result),
            Message::OpenHit(chat, id) => {
                return self.open_hit(chat, id);
            }
            Message::ShowPinned => return self.show_pinned(),
            Message::HideTint(id) => self.hide_tint(&id),
            Message::Escape => return self.step_back(),
            Message::Filter(filter) => {
                self.filter = filter;

                // the archive is a page without a search field
                if filter == Filter::Archived {
                    self.search = Search::default();
                }
            }
            Message::ShowAllChats => {
                self.filter = Filter::All;
                self.search = Search::default();
            }
            Message::OpenChat(id) => {
                return self.open(id);
            }
            Message::LoadOlder => return self.load_older(),
            Message::LoadNewer => {
                return self.load_newer();
            }
            Message::ShowNewest => return self.show_newest(),
            Message::Scrolled(from_end) => return self.notice_scroll(from_end),
            Message::Jumped(from_end) => return self.finish_jump(from_end),
            Message::LinkAgain => self.start_over(Command::LinkAgain),
            Message::Restart => self.start_over(Command::Restart),
            Message::CheckToast(now) => {
                self.hide_old_toast(now);

                return self.delete_when_due(now);
            }
            Message::RemoveExpired => self.remove_expired(),
            Message::HistoryIsQuiet(step) => return self.finish_first_load(step),
            Message::HistoryUnanswered(id) => self.give_up_history_request(&id),

            Message::OpenMenu(menu, at) => self.open_menu(menu, at),
            Message::CloseLayer => self.layer = None,
            Message::ModifiersChanged(modifiers) => self.modifiers = modifiers,
            Message::Act(id, action) => return self.act_on_message(id, action),
            Message::Select(message) => return self.update_selection(message),
            Message::Delete(message) => return self.update_deletion(message),
            Message::Forward(message) => return self.update_forward(message),
            Message::GroupLoaded(id, result) => self.finish_group_load(&id, result),
            Message::Toast(text) => self.show_toast(text),

            Message::StopAnswering => {
                self.stop_answering();
            }
            Message::Edit(action) => self.change_draft(action),
            Message::Send => return self.send_draft(),
            Message::PickImage => return file_window::pick_image(),
            Message::ImagePicked(path) => return self.send_picture(path),
            Message::SaveCopy(path) => return file_window::save_copy(path),
            Message::Nothing => {}
            Message::ShowSticker(id) => return self.show_sticker(id),
            Message::HideSticker(id) => self.hide_sticker(&id),
            Message::RetrySticker(id) => return self.retry_sticker(id),
            Message::StickerLoaded(id, result) => self.finish_sticker(id, result),
            Message::Photo(id, message) => return self.update_photo(id, message),
            Message::Viewer(message) => return self.update_viewer(message),
            Message::ShowAvatar(id) => return self.show_avatar(id),
            Message::AvatarLoaded(id, cached) => return self.finish_avatar_load(id, cached),
            Message::AvatarFetched(id, result) => return self.finish_avatar_fetch(id, result),
            Message::RetryAvatar(id) => return self.retry_avatar(id),

            Message::Finished(result) => {
                if let Err(error) = result {
                    self.show_toast(error);
                }

                self.reload();
            }
        }

        Task::none()
    }

    fn apply(&mut self, update: Update) -> Task<Message> {
        match update {
            Update::Ready(commands) => self.commands = Some(commands),
            Update::Client(client) => {
                self.client = Some(client);
                self.learn_own_id();
            }

            Update::QrCode(code) => match qr_code::Data::new(&code) {
                Ok(data) => self.screen = Screen::QrCode(data),
                Err(error) => {
                    log::error!("failed to draw the QR code: {error}");
                    self.screen = Screen::Stopped(StopReason::CouldNotStart);
                }
            },
            Update::Paired => {
                self.screen = Screen::Chats;
                self.expect_history(None);
            }
            Update::AccountChanged => self.forget_chats(),
            Update::Connected => {
                self.screen = Screen::Chats;
                self.connection = match self.first_load {
                    Some(_) => Connection::Syncing,
                    None => Connection::Online,
                };
                self.learn_own_id();
                self.announce_presence();

                // an answer from before does not come any more
                self.history_requests = HistoryRequests::default();

                return Task::batch([
                    self.restart_media(),
                    self.mark_open_chat_read(),
                    self.load_open_group(),
                    self.fetch_waiting_avatars(),
                    self.wait_for_quiet(),
                ]);
            }
            Update::Disconnected => self.connection = Connection::Offline,
            Update::OwnNameKnown => self.announce_presence(),
            Update::Stopped(reason) => {
                self.connection = Connection::Offline;
                self.screen = Screen::Stopped(reason);
            }

            Update::ChatsChanged => self.reload(),
            Update::HistoryStarted(percent) => self.expect_history(percent),
            Update::HistoryImported { is_complete } => {
                if !is_complete {
                    self.show_toast("Some messages could not be loaded");
                }

                self.reload();

                return self.wait_for_quiet();
            }
            Update::HistoryAnswered(id) => self.finish_history_request(&id),
            Update::AvatarChanged(id) => return self.reload_avatar(id),
            Update::NewMessage(incoming) => return self.receive(incoming),
            Update::Closed => return iced::exit(),
        }

        Task::none()
    }

    // the chats stay, the same number can come back
    fn start_over(&mut self, command: Command) {
        self.screen = Screen::Waiting;
        self.connection = Connection::Connecting;
        self.layer = None;
        self.viewer = None;
        self.first_load = None;
        self.history_requests = HistoryRequests::default();
        self.command(command);
    }

    // another number was linked, nothing of the old one may stay on screen
    fn forget_chats(&mut self) {
        self.open_chat = None;
        self.search = Search::default();
        self.panel = None;
        self.layer = None;
        self.viewer = None;
        self.pending_deletion = None;
        self.drafts.clear();
        self.stickers.clear();
        self.photos.clear();
        self.avatars.clear();
        self.waiting_avatars.clear();
        self.reload();
    }

    /// Unknown until this device is linked.
    fn learn_own_id(&mut self) {
        let phone = self.client.as_ref().and_then(|client| client.pn());

        self.own_id = phone.map(|phone| phone.to_non_ad_string());
    }

    fn handle_window(&mut self, event: window::Event) -> Task<Message> {
        match event {
            window::Event::Focused => {
                self.window_is_focused = true;
                self.announce_presence();

                // a change can get lost on its way through iced
                let theme = system::theme().map(Message::SystemTheme);

                return Task::batch([theme, self.mark_open_chat_read()]);
            }
            window::Event::Unfocused => {
                self.window_is_focused = false;
                self.announce_presence();
            }
            window::Event::Opened { size, .. } => {
                self.window_width = size.width;

                // only a change is reported, not what it is at the start
                return window::latest()
                    .and_then(window::scale_factor)
                    .map(Message::Rescaled);
            }
            window::Event::Resized(size) => self.window_width = size.width,
            window::Event::Rescaled(scale) => return Task::done(Message::Rescaled(scale)),
            window::Event::CloseRequested => {
                // whatsapp answers with Closed once its state is saved
                let was_asked = self.command(Command::Quit);

                if !was_asked {
                    return iced::exit();
                }
            }
            _ => {}
        }

        Task::none()
    }

    // the phone only rings while nobody sits in front of this window
    fn announce_presence(&self) {
        if self.is_online() {
            self.command(Command::SetAvailable(self.window_is_focused));
        }
    }

    fn command(&self, command: Command) -> bool {
        let Some(commands) = &self.commands else {
            return false;
        };

        commands.try_send(command).is_ok()
    }

    fn receive(&mut self, incoming: Incoming) -> Task<Message> {
        self.reload();

        let is_open = self
            .open_chat
            .as_ref()
            .is_some_and(|chat| chat.id == incoming.chat);

        if is_open && self.window_is_focused {
            return self.mark_open_chat_read();
        }

        if !incoming.muted {
            notification::show(incoming.title, incoming.body);
        }

        Task::none()
    }

    fn open(&mut self, id: String) -> Task<Message> {
        if !self.switch_chat(&id) {
            return operation::focus(COMPOSER);
        }

        Task::batch([
            self.show_newest(),
            self.load_open_group(),
            operation::focus(COMPOSER),
        ])
    }

    fn show_newest(&mut self) -> Task<Message> {
        let Some(chat) = &mut self.open_chat else {
            return Task::none();
        };

        // older messages are only worth keeping when nothing is missing after them
        if chat.until.take().is_some() {
            chat.limit = PAGE_SIZE;
        }

        chat.sees_newest = true;
        chat.is_jumping = false;
        self.reload();

        // the list is anchored to the bottom, so its start is the newest message
        let scroll_down = operation::snap_to(MESSAGE_LIST, scrollable::RelativeOffset::START);

        Task::batch([scroll_down, self.mark_open_chat_read()])
    }

    fn notice_scroll(&mut self, from_end: f32) -> Task<Message> {
        let Some(chat) = &mut self.open_chat else {
            return Task::none();
        };

        if chat.is_jumping {
            return Task::none();
        }

        let saw_newest = chat.sees_newest;
        chat.sees_newest = chat.until.is_none() && from_end < NEAR_END;

        if saw_newest || !chat.sees_newest {
            return Task::none();
        }

        self.mark_open_chat_read()
    }

    /// Returns false when nothing changed. The messages are there after a reload.
    fn switch_chat(&mut self, id: &str) -> bool {
        // the stickers on screen would not ask for their pictures a second time
        if self.open_chat.as_ref().is_some_and(|open| open.id == id) {
            return false;
        }

        // the name follows with the messages, someone from a group can have no chat yet
        self.open_chat = Some(OpenChat {
            id: String::from(id),
            name: String::new(),
            is_group: id.ends_with("@g.us"),
            messages: Vec::new(),
            has_older: false,
            limit: PAGE_SIZE,
            until: None,
            sees_newest: true,
            pinned: Vec::new(),
            shown_pin: 0,
            selection: None,
            group: None,
            is_jumping: false,
        });
        self.layer = None;
        self.viewer = None;
        self.stickers.clear();
        self.photos.clear();
        self.panel = None;
        self.found = None;
        self.drafts.entry(id.to_string()).or_default();

        true
    }

    fn reload(&mut self) {
        if let Err(error) = self.reload_from_store() {
            self.show_toast(format!("Could not read the chats: {error}"));
        }
    }

    fn reload_from_store(&mut self) -> rusqlite::Result<()> {
        self.chats = self.store.chats()?;

        self.reload_panel()?;
        self.reload_viewer()?;

        let Some(open) = &mut self.open_chat else {
            return Ok(());
        };

        // the chat moves to a new id once its phone number is known
        let current_id = self.store.resolve(&open.id)?;

        if current_id != open.id {
            if let Some(draft) = self.drafts.remove(&open.id) {
                self.drafts.insert(current_id.clone(), draft);
            }

            open.id = current_id;
        }

        open.name = self.store.chat_name(&open.id)?;
        open.messages = self.store.messages(&open.id, open.limit, open.until)?;
        open.has_older = open.messages.len() == open.limit as usize;

        open.pinned = self.store.pinned_messages(&open.id)?;

        if let Some(deletion) = &self.pending_deletion {
            open.messages.retain(|message| !deletion.hides(&open.id, &message.id));
        }

        // nothing on screen can stop a sticker whose message is no longer in the list
        let messages = &open.messages;
        self.stickers
            .retain(|id, _| messages.iter().any(|message| message.id == *id));
        self.photos
            .retain(|id, _| messages.iter().any(|message| message.id == *id));

        Ok(())
    }

    fn mark_open_chat_read(&self) -> Task<Message> {
        let Some(chat) = &self.open_chat else {
            return Task::none();
        };

        let Some(client) = &self.client else {
            return Task::none();
        };

        let has_unread = self
            .chats
            .iter()
            .any(|entry| entry.id == chat.id && entry.is_unread());

        if !has_unread || !chat.sees_newest || !self.window_is_focused || !self.is_online() {
            return Task::none();
        }

        let mark = whatsapp::mark_read(client.clone(), self.store.clone(), chat.id.clone());

        Task::perform(mark, Message::Finished)
    }

    fn send_picture(&mut self, path: PathBuf) -> Task<Message> {
        let (Some(chat), Some(client)) = (&self.open_chat, &self.client) else {
            return Task::none();
        };

        let send = whatsapp::send_image(
            client.clone(),
            self.store.clone(),
            chat.id.clone(),
            path,
        );

        self.start_send(send)
    }

    fn start_send(
        &mut self,
        send: impl Future<Output = Result<(), String>> + Send + 'static,
    ) -> Task<Message> {
        let show_pending = async {
            // the send stores its bubble first, give it a moment before reloading
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;

            Ok(())
        };

        Task::batch([
            self.show_newest(),
            Task::perform(send, |result| {
                Message::Finished(result.map_err(|error| format!("Not sent: {error}")))
            }),
            Task::perform(show_pending, Message::Finished),
        ])
    }
}

// what the app wants to know of everything that happens to its window
pub fn read_event(event: &Event) -> Option<Message> {
    match event {
        Event::Window(
            event @ (window::Event::CloseRequested
            | window::Event::Focused
            | window::Event::Unfocused
            | window::Event::Opened { .. }
            | window::Event::Resized(_)
            | window::Event::Rescaled(_)),
        ) => Some(Message::Window(event.clone())),
        Event::Keyboard(event) => read_shortcut(event),
        _ => None,
    }
}

fn read_shortcut(event: &keyboard::Event) -> Option<Message> {
    if let keyboard::Event::ModifiersChanged(modifiers) = event {
        return Some(Message::ModifiersChanged(*modifiers));
    }

    let keyboard::Event::KeyPressed {
        key,
        physical_key,
        modifiers,
        repeat: false,
        ..
    } = event
    else {
        return None;
    };

    if *key == Key::Named(key::Named::Escape) {
        return Some(Message::Escape);
    }

    is_chat_search(key, *physical_key, *modifiers).then_some(Message::ShowChatSearch)
}

/// Ctrl+Alt+Shift+F, the same as in WhatsApp Web.
pub fn is_chat_search(key: &Key, physical_key: key::Physical, modifiers: Modifiers) -> bool {
    let wanted = Modifiers::CTRL | Modifiers::ALT | Modifiers::SHIFT;

    modifiers.contains(wanted) && key.to_latin(physical_key) == Some('f')
}

fn read_theme(name: &str) -> Option<Mode> {
    match name {
        "light" => Some(Mode::Light),
        "dark" => Some(Mode::Dark),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn chosen_theme_wins_and_is_there_after_a_restart() {
        let store = Arc::new(Store::open(Path::new(":memory:")).unwrap());

        // the task that comes with the app would connect, nothing here runs it
        let (mut app, _) = App::new(store.clone());
        assert!(app.is_dark());

        let _ = app.update(Message::SystemTheme(Mode::Light));
        assert!(!app.is_dark());

        let _ = app.update(Message::SwitchTheme);
        assert!(app.is_dark());

        store.clear().unwrap();
        let (mut app, _) = App::new(store);
        let _ = app.update(Message::SystemTheme(Mode::Light));
        assert!(app.is_dark());
    }

    #[test]
    fn i_am_only_available_in_front_of_the_window() {
        let store = Arc::new(Store::open(Path::new(":memory:")).expect("failed to open store"));
        let (mut app, _) = App::new(store);
        let (commands, mut inbox) = mpsc::channel(8);

        for update in [Update::Ready(commands), Update::Connected] {
            let _ = app.update(Message::WhatsApp(update));
        }

        for event in [window::Event::Focused, window::Event::Unfocused] {
            let _ = app.update(Message::Window(event));
        }

        // nothing can be said without a connection
        let _ = app.update(Message::WhatsApp(Update::Disconnected));
        let _ = app.update(Message::Window(window::Event::Focused));

        let mut announced = Vec::new();

        while let Ok(command) = inbox.try_recv() {
            announced.push(command);
        }

        assert!(matches!(
            announced[..],
            [
                Command::SetAvailable(false),
                Command::SetAvailable(true),
                Command::SetAvailable(false),
            ]
        ));
    }
}
