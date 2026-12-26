use std::fmt::Write;

use chrono::{DateTime, Local};
use iced::Task;

use super::{App, Message, file_window};
use crate::store::{self, Kind};
use crate::whatsapp;

impl App {
    // reads what is stored here, the phone can have more
    pub(super) fn export_chat(&self, id: String) -> Task<Message> {
        let store = self.store.clone();
        let name = self.chat(&id).map_or("chat", |chat| chat.name.as_str());
        let file_name = format!("WhatsApp Chat with {}.txt", file_safe(name));

        file_window::save_new(file_name, move |target| {
            let messages = store
                .messages(&id, u32::MAX, None)
                .map_err(|error| error.to_string())?;

            std::fs::write(target, written_out(&messages)).map_err(|error| error.to_string())
        })
    }
}

fn file_safe(name: &str) -> String {
    name.replace(|letter: char| letter.is_control() || "/\\:*?\"<>|".contains(letter), "_")
}

// one line each, as whatsapp writes them
fn written_out(messages: &[store::Message]) -> String {
    let mut text = String::new();

    for message in messages {
        let sent_at = DateTime::from_timestamp(message.sent_at, 0).unwrap_or_default();
        let sent_at = sent_at.with_timezone(&Local).format("%Y-%m-%d, %H:%M");
        let sender = if message.from_me { "You" } else { &message.sender_name };

        // writing to a text cannot fail
        let _ = writeln!(text, "{sent_at} - {sender}: {}", words_of(message));
    }

    text
}

fn words_of(message: &store::Message) -> String {
    if message.is_deleted() {
        return String::from("This message was deleted");
    }

    if let Some(notice) = whatsapp::notice(message.kind) {
        return String::from(notice);
    }

    if message.kind == Kind::Text {
        return message.text.clone();
    }

    format!("<Media omitted> {}", message.text).trim_end().into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::made_up_message;

    #[test]
    fn a_chat_becomes_one_line_per_message() {
        let theirs = store::Message {
            sender_name: "Ana".into(),
            text: "halo".into(),
            ..made_up_message(false, 0)
        };
        let photo = store::Message {
            kind: Kind::Photo,
            text: String::new(),
            ..made_up_message(true, 60)
        };

        let text = written_out(&[theirs, photo]);
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with(" - Ana: halo"));
        assert!(lines[1].ends_with(" - You: <Media omitted>"));
    }

    #[test]
    fn a_name_cannot_lead_to_another_folder() {
        assert_eq!(file_safe("../a:b"), ".._a_b");
    }
}
