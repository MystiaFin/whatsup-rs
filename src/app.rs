mod stickers;

pub use stickers::Sticker;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use iced::widget::{operation, qr_code, scrollable, text_editor};
use iced::theme::Mode;
use iced::{Event, Subscription, Task, Theme, clipboard, event, stream, system, window};
use tokio::sync::mpsc;
use whatsapp_rust::Client;

use crate::notification;
use crate::store::{self, Chat, Store};
use crate::view::style;
use crate::whatsapp::{self, Command, Incoming, Update};

pub const MESSAGE_LIST: &str = "messages";
pub const COMPOSER: &str = "composer";

const PAGE_SIZE: u32 = 100;
const WAITING_UPDATES: usize = 256;

pub struct App {
    store: Arc<Store>,
    client: Option<Arc<Client>>,
    commands: Option<mpsc::Sender<Command>>,

    pub screen: Screen,
    pub connection: Connection,
    pub notice: Option<String>,

    pub chats: Vec<Chat>,
    pub search: String,
    pub open_chat: Option<OpenChat>,
    /// kept per chat, so switching away does not lose a half-written message
    drafts: HashMap<String, text_editor::Content>,
    /// by message id, only for the open chat
    pub stickers: HashMap<String, Sticker>,

    system_theme: Mode,
    window_is_focused: bool,
}

pub enum Screen {
    Waiting,
    QrCode(qr_code::Data),
    Stopped(String),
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
}

#[derive(Debug, Clone)]
pub enum Message {
    WhatsApp(Update),
    Window(window::Event),
    SystemTheme(Mode),

    Search(String),
    OpenChat(String),
    LoadOlder,
    LinkAgain,
    DismissNotice,

    Edit(text_editor::Action),
    Send,
    PickImage,
    ImagePicked(Option<PathBuf>),
    LoadImage(String),
    ShowSticker(String),
    HideSticker(String),
    RetrySticker(String),
    StickerLoaded(String, Sticker),
    OpenImage(PathBuf),
    Copy(String),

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
            notice: None,
            chats: Vec::new(),
            search: String::new(),
            open_chat: None,
            drafts: HashMap::new(),
            stickers: HashMap::new(),
            system_theme: Mode::None,
            window_is_focused: true,
        };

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
        let window_events = event::listen_with(|event, _status, _window| match event {
            Event::Window(
                event @ (window::Event::CloseRequested
                | window::Event::Focused
                | window::Event::Unfocused),
            ) => Some(Message::Window(event)),
            _ => None,
        });

        Subscription::batch([
            window_events,
            system::theme_changes().map(Message::SystemTheme),
        ])
    }

    /// Dark unless the desktop says it is light.
    pub fn theme(&self) -> Theme {
        style::theme(self.system_theme != Mode::Light)
    }

    pub fn draft(&self) -> Option<&text_editor::Content> {
        let chat = self.open_chat.as_ref()?;

        self.drafts.get(&chat.id)
    }

    pub fn is_online(&self) -> bool {
        matches!(self.connection, Connection::Online | Connection::Syncing)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::WhatsApp(update) => return self.apply(update),
            Message::Window(event) => return self.handle_window(event),
            Message::SystemTheme(mode) => self.system_theme = mode,

            Message::Search(text) => self.search = text,
            Message::OpenChat(id) => return self.open(id),
            Message::LoadOlder => {
                if let Some(chat) = &mut self.open_chat {
                    chat.limit += PAGE_SIZE;
                }

                self.reload();
            }
            Message::LinkAgain => {
                self.screen = Screen::Waiting;
                self.open_chat = None;
                self.drafts.clear();
                self.stickers.clear();
                self.command(Command::LinkAgain);
            }
            Message::DismissNotice => self.notice = None,

            Message::Edit(action) => {
                if let Some(chat) = &self.open_chat
                    && let Some(draft) = self.drafts.get_mut(&chat.id)
                {
                    draft.perform(action);
                }
            }
            Message::Send => return self.send_draft(),
            Message::PickImage => return Task::perform(pick_image(), Message::ImagePicked),
            Message::ImagePicked(Some(path)) => return self.send_picture(path),
            Message::ImagePicked(None) => {}
            Message::LoadImage(id) => return self.load_image(id),
            Message::ShowSticker(id) => return self.show_sticker(id),
            Message::HideSticker(id) => self.hide_sticker(&id),
            Message::RetrySticker(id) => return self.retry_sticker(id),
            Message::StickerLoaded(id, sticker) => self.finish_sticker(id, sticker),
            Message::OpenImage(path) => {
                if let Err(error) = open::that_detached(path) {
                    self.notice = Some(format!("Could not open the photo: {error}"));
                }
            }
            Message::Copy(text) => {
                self.notice = Some("Message copied.".into());

                return clipboard::write(text);
            }

            Message::Finished(result) => {
                if let Err(error) = result {
                    self.notice = Some(error);
                }

                self.reload();
            }
        }

        Task::none()
    }

    fn apply(&mut self, update: Update) -> Task<Message> {
        match update {
            Update::Ready(commands) => self.commands = Some(commands),
            Update::Client(client) => self.client = Some(client),

            Update::QrCode(code) => match qr_code::Data::new(&code) {
                Ok(data) => self.screen = Screen::QrCode(data),
                Err(error) => {
                    self.screen = Screen::Stopped(format!("Could not draw the QR code: {error}"));
                }
            },
            Update::Paired => {
                self.screen = Screen::Chats;
                self.connection = Connection::Syncing;
            }
            Update::Connected => {
                self.screen = Screen::Chats;
                self.connection = Connection::Online;

                return self.mark_open_chat_read();
            }
            Update::Disconnected => self.connection = Connection::Offline,
            Update::Stopped(reason) => {
                self.connection = Connection::Offline;
                self.screen = Screen::Stopped(reason);
            }

            Update::ChatsChanged => self.reload(),
            Update::NewMessage(incoming) => return self.receive(incoming),
            Update::Closed => return iced::exit(),
        }

        Task::none()
    }

    fn handle_window(&mut self, event: window::Event) -> Task<Message> {
        match event {
            window::Event::Focused => {
                self.window_is_focused = true;

                return self.mark_open_chat_read();
            }
            window::Event::Unfocused => self.window_is_focused = false,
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
        let Some(chat) = self.chats.iter().find(|chat| chat.id == id) else {
            return Task::none();
        };

        // the stickers on screen would not ask for their pictures a second time
        if self.open_chat.as_ref().is_some_and(|open| open.id == id) {
            return operation::focus(COMPOSER);
        }

        self.stickers.clear();
        self.open_chat = Some(OpenChat {
            id: id.clone(),
            name: chat.name.clone(),
            is_group: chat.is_group(),
            messages: Vec::new(),
            has_older: false,
            limit: PAGE_SIZE,
        });
        self.drafts.entry(id).or_default();
        self.reload();

        // the list is anchored to the bottom, so its start is the newest message
        let scroll_down = operation::snap_to(MESSAGE_LIST, scrollable::RelativeOffset::START);

        Task::batch([
            scroll_down,
            operation::focus(COMPOSER),
            self.mark_open_chat_read(),
        ])
    }

    fn reload(&mut self) {
        if let Err(error) = self.reload_from_store() {
            self.notice = Some(format!("Could not read the chats: {error}"));
        }
    }

    fn reload_from_store(&mut self) -> rusqlite::Result<()> {
        self.chats = self.store.chats()?;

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
        open.messages = self.store.messages(&open.id, open.limit)?;
        open.has_older = open.messages.len() == open.limit as usize;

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
            .any(|entry| entry.id == chat.id && entry.unread > 0);

        if !has_unread || !self.window_is_focused || !self.is_online() {
            return Task::none();
        }

        let mark = whatsapp::mark_read(client.clone(), self.store.clone(), chat.id.clone());

        Task::perform(mark, Message::Finished)
    }

    fn send_draft(&mut self) -> Task<Message> {
        if !self.is_online() {
            self.notice = Some("You are offline, the message was not sent.".into());

            return Task::none();
        }

        let (Some(chat), Some(client)) = (&self.open_chat, &self.client) else {
            return Task::none();
        };

        let Some(draft) = self.drafts.get_mut(&chat.id) else {
            return Task::none();
        };

        let text = draft.text().trim().to_string();

        if text.is_empty() {
            return Task::none();
        }

        *draft = text_editor::Content::new();

        let send = whatsapp::send_text(client.clone(), self.store.clone(), chat.id.clone(), text);

        self.start_send(send)
    }

    fn send_picture(&mut self, path: PathBuf) -> Task<Message> {
        let (Some(chat), Some(client)) = (&self.open_chat, &self.client) else {
            return Task::none();
        };

        let send = whatsapp::send_image(client.clone(), self.store.clone(), chat.id.clone(), path);

        self.start_send(send)
    }

    fn start_send(
        &self,
        send: impl Future<Output = Result<(), String>> + Send + 'static,
    ) -> Task<Message> {
        let show_pending = async {
            // the send stores its bubble first, give it a moment before reloading
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;

            Ok(())
        };

        Task::batch([
            Task::perform(send, |result| {
                Message::Finished(result.map_err(|error| format!("Not sent: {error}")))
            }),
            Task::perform(show_pending, Message::Finished),
        ])
    }

    fn load_image(&mut self, id: String) -> Task<Message> {
        let (Some(chat), Some(client)) = (&self.open_chat, &self.client) else {
            self.notice = Some("Connect first to load photos.".into());

            return Task::none();
        };

        let download =
            whatsapp::download_media(client.clone(), self.store.clone(), chat.id.clone(), id);

        Task::perform(download, |result| {
            let result = result.map(|_path| ());

            Message::Finished(result.map_err(|error| format!("Could not load the photo: {error}")))
        })
    }
}

async fn pick_image() -> Option<PathBuf> {
    let file = rfd::AsyncFileDialog::new()
        .add_filter("Images", &["jpg", "jpeg", "png", "webp"])
        .pick_file()
        .await?;

    Some(file.path().to_path_buf())
}
