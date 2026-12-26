// `live` opens the app again after each change, and this leads back to the chat that was open.
// without the variable that it sets nothing is written
use std::fs;
use std::path::PathBuf;

use iced::Task;

use super::{ChatMessage, Message};

fn file() -> Option<PathBuf> {
    std::env::var_os("WHATSUP_PLACE").map(PathBuf::from)
}

pub fn remember_chat(id: &str) {
    let Some(file) = file() else {
        return;
    };

    if let Err(error) = fs::write(file, id) {
        log::warn!("failed to remember the open chat: {error}");
    }
}

pub fn go_back() -> Task<Message> {
    match file().and_then(|file| fs::read_to_string(file).ok()) {
        Some(id) => Task::done(Message::Chat(ChatMessage::Open(id))),
        None => Task::none(),
    }
}
