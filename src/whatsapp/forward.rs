use std::path::Path;
use std::sync::Arc;

use whatsapp_rust::prelude::{MessageField, wa};

use super::message::{forwarded, load_original};
use super::write::{Problem, TextToSend, add_unsent, write_text};
use crate::paths;
use crate::phone::format_phone;
use crate::store::{Original, Store};

pub struct Forward {
    pub from_chat: String,
    // oldest first
    pub ids: Vec<String>,
    pub contact: Option<ContactCard>,
    pub to_chats: Vec<String>,
    // sent after the messages, empty for none
    pub note: String,
}

#[derive(Debug, Clone)]
pub struct ContactCard {
    pub name: String,
    // only digits, with the country code
    pub number: String,
}

impl ContactCard {
    fn to_message(&self) -> wa::Message {
        // these letters divide the parts of a card
        let mut name = String::new();

        for letter in self.name.chars().filter(|letter| !letter.is_control()) {
            if matches!(letter, ',' | ';' | '\\') {
                name.push('\\');
            }

            name.push(letter);
        }

        let number = &self.number;
        let phone = format_phone(number);
        let card = [
            "BEGIN:VCARD",
            "VERSION:3.0",
            &format!("N:;{name};;;"),
            &format!("FN:{name}"),
            &format!("TEL;type=CELL;waid={number}:{phone}"),
            "END:VCARD",
        ];

        let mut contact = wa::message::ContactMessage::default();
        contact.display_name = Some(self.name.clone());
        contact.vcard = Some(card.join("\n"));

        let mut message = wa::Message::default();
        message.contact_message = MessageField::some(contact);

        message
    }
}

// writes them down, outbox.rs sends them. a problem with one does not stop the rest
pub async fn forward(store: Arc<Store>, forward: Forward) -> Result<(), String> {
    let mut last_problem = None;

    for to_chat in &forward.to_chats {
        for id in &forward.ids {
            if let Err(problem) = copy_message(&store, &forward.from_chat, id, to_chat).await {
                last_problem = Some(problem);
            }
        }

        if let Some(contact) = &forward.contact
            && let Err(problem) = add_unsent(&store, to_chat, &contact.to_message(), None)
        {
            last_problem = Some(problem);
        }

        if forward.note.is_empty() {
            continue;
        }

        let note = TextToSend {
            chat: to_chat.clone(),
            text: forward.note.clone(),
            answers: None,
        };

        if let Err(problem) = write_text(&store, note) {
            last_problem = Some(problem);
        }
    }

    match last_problem {
        Some(problem) => Err(problem.to_string()),
        None => Ok(()),
    }
}

async fn copy_message(
    store: &Store,
    from_chat: &str,
    id: &str,
    to_chat: &str,
) -> Result<(), Problem> {
    let original = load_original(store, from_chat, id)?;
    let message = forwarded(&original)?;
    let copy_id = add_unsent(store, to_chat, &message, None)?;

    copy_file(store, &original, to_chat, &copy_id).await;

    Ok(())
}

// each message has a file of its own, so one can be deleted without the other
async fn copy_file(store: &Store, original: &Original, to_chat: &str, copy_id: &str) {
    let Some(source) = original.media_path.as_deref().map(Path::new) else {
        return;
    };

    let extension = source
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("bin");
    let copy = paths::media_file(to_chat, copy_id, extension);

    let copied = match tokio::fs::copy(source, &copy).await {
        Ok(_) => store
            .set_media_path(to_chat, copy_id, &copy)
            .map_err(|error| error.to_string()),
        Err(error) => Err(error.to_string()),
    };

    // it can still be downloaded again
    if let Err(error) = copied {
        log::warn!("failed to copy the file of a forwarded message: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_contact_cannot_add_lines_to_its_card() {
        let contact = ContactCard { name: "Ana; the\nfirst".into(), number: "12025550143".into() };
        let message = contact.to_message();
        let card = message.contact_message.as_option().unwrap().vcard.as_deref().unwrap();

        assert_eq!(card.lines().count(), 6);
        assert!(card.contains("FN:Ana\\; thefirst\n"));
        assert!(card.contains("waid=12025550143:+1 202-555-0143"));
    }
}
