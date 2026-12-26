#[cfg(target_os = "linux")]
#[path = "notification/linux.rs"]
mod system;
#[cfg(windows)]
#[path = "notification/windows.rs"]
mod system;

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use iced::{Task, stream};
use tokio::sync::mpsc;

const LONGEST_BODY: usize = 200;
const WAITING: usize = 32;

// one per chat, a new one takes the place of the earlier one
#[derive(Debug)]
pub struct Notice {
    pub chat: String,
    pub title: String,
    pub body: String,
    // none when the chat has no picture here
    pub picture: Option<PathBuf>,
}

// someone clicked on the notification of this chat
#[derive(Debug, Clone)]
pub struct Press {
    pub chat: String,
    // the permission to come to the front, none when the desktop gave none
    pub token: Option<String>,
}

enum Order {
    Show(Notice),
    // the notification of this chat
    Close(String),
}

pub struct Notifier {
    orders: mpsc::Sender<Order>,
}

impl Notifier {
    // the task runs as long as the app does
    pub fn start() -> (Self, Task<Press>) {
        let (orders, inbox) = mpsc::channel(WAITING);
        // a task can only be started once, the lock hands it over
        let inbox = Mutex::new(Some(inbox));

        let serve = Task::stream(stream::channel(WAITING, async move |presses| {
            let inbox = inbox.lock().unwrap_or_else(PoisonError::into_inner).take();

            if let Some(inbox) = inbox
                && let Err(error) = system::serve(inbox, presses).await
            {
                log::warn!("there are no notifications: {error}");
            }
        }));

        (Self { orders }, serve)
    }

    pub fn show(&self, mut notice: Notice) {
        notice.body = notice.body.chars().take(LONGEST_BODY).collect();

        let _ = self.orders.try_send(Order::Show(notice));
    }

    pub fn close(&self, chat: String) {
        let _ = self.orders.try_send(Order::Close(chat));
    }
}
