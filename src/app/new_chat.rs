use iced::Task;
use iced::widget::operation;

use super::{App, Message, SidePage};
use crate::store::Contact;
use crate::whatsapp::{self, read_number};

pub const NEW_CHAT_SEARCH: &str = "new chat search";
pub const NUMBER_FIELD: &str = "number";

// everyone from the address book, and numbers that are not in it
#[derive(Default)]
pub struct NewChat {
    pub search: String,
    pub contacts: Vec<Contact>,
    // what was typed on the page with the digits, none while the contacts are there
    pub number: Option<String>,
    // whatsapp is asked whether it knows this one
    pub looked_up: Option<String>,
}

#[derive(Debug, Clone)]
pub enum NewChatMessage {
    Open,
    Search(String),
    ShowNumber,
    TypeNumber(String),
    // a number or a name with an @
    LookUp(String),
    // the same without the page being open
    ChatWith(String),
    // what was looked up, and the id of the chat with them
    Found(String, Result<Option<String>, String>),
    Start(String),
}

impl App {
    pub(super) fn update_new_chat(&mut self, message: NewChatMessage) -> Task<Message> {
        match message {
            NewChatMessage::Open => {
                self.show_new_chat();

                return operation::focus(NEW_CHAT_SEARCH);
            }
            NewChatMessage::Start(id) => {
                self.side = None;

                return self.open(id);
            }
            NewChatMessage::ChatWith(wanted) => {
                self.show_new_chat();

                if let Some(SidePage::NewChat(page)) = &mut self.side {
                    page.search = wanted.clone();
                }

                return self.look_up(wanted);
            }
            NewChatMessage::LookUp(wanted) => return self.look_up(wanted),
            NewChatMessage::Found(wanted, result) => return self.finish_look_up(&wanted, result),
            _ => {}
        }

        let Some(SidePage::NewChat(page)) = &mut self.side else {
            return Task::none();
        };

        match message {
            NewChatMessage::Search(text) => page.search = text,
            NewChatMessage::ShowNumber => {
                page.number = Some(String::new());

                return operation::focus(NUMBER_FIELD);
            }
            NewChatMessage::TypeNumber(text) => page.number = Some(text),
            _ => {}
        }

        Task::none()
    }

    pub(super) fn show_new_chat(&mut self) {
        self.layer = None;
        self.chat_selection = None;
        self.side = Some(SidePage::NewChat(NewChat::default()));
        self.reload();
    }

    // nothing is written to anybody, whatsapp only says whether there is such an account
    fn look_up(&mut self, wanted: String) -> Task<Message> {
        let Some(client) = self.online_client() else {
            return self.say_offline();
        };

        let Some(SidePage::NewChat(page)) = &mut self.side else {
            return Task::none();
        };

        if page.looked_up.is_some() {
            return Task::none();
        }

        let store = self.store.clone();
        let asked = wanted.clone();
        let done = move |result| Message::NewChat(NewChatMessage::Found(asked.clone(), result));

        let task = if let Some(digits) = read_number(&wanted) {
            Task::perform(whatsapp::find_number(client, store, digits), done)
        } else if wanted.starts_with('@') {
            Task::perform(whatsapp::find_username(client, store, wanted.clone()), done)
        } else {
            self.show_toast("Enter the whole number with its country code");

            return Task::none();
        };

        page.looked_up = Some(wanted);

        task
    }

    fn finish_look_up(&mut self, wanted: &str, result: Result<Option<String>, String>) -> Task<Message> {
        let Some(SidePage::NewChat(page)) = &mut self.side else {
            return Task::none();
        };

        // another page of the same kind can be open by now
        if page.looked_up.as_deref() != Some(wanted) {
            return Task::none();
        }

        page.looked_up = None;

        match result {
            Ok(Some(id)) => {
                self.side = None;

                return self.open(id);
            }
            Ok(None) => self.show_toast(format!("{wanted} is not on WhatsApp")),
            Err(error) => self.show_failure("WhatsApp could not be asked for it", error),
        }

        Task::none()
    }
}

// the letter a contact stands below, "#" for everything without one
pub fn letter_of(name: &str) -> char {
    let first = name.chars().next().filter(|letter| letter.is_alphabetic());

    first.and_then(|letter| letter.to_uppercase().next()).unwrap_or('#')
}

// "#" first, then the letters, by name below each
pub fn sections<'a>(contacts: &'a [Contact], search: &str) -> Vec<(char, Vec<&'a Contact>)> {
    let wanted = search.trim().to_lowercase();
    // a number is found however it is written
    let digits: String = wanted.chars().filter(char::is_ascii_digit).collect();
    let is_number = !digits.is_empty() && !wanted.chars().any(char::is_alphabetic);
    let mut sections = std::collections::BTreeMap::<(bool, char), Vec<&Contact>>::new();

    for contact in contacts {
        let has_name = contact.name.to_lowercase().contains(&wanted);
        let has_number = is_number && contact.id.contains(&digits);

        if has_name || has_number {
            let letter = letter_of(&contact.name);

            sections.entry((letter != '#', letter)).or_default().push(contact);
        }
    }

    sections.into_iter().map(|((_, letter), contacts)| (letter, contacts)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::layers::tests::{FRIEND, app_with_open_chat};
    use crate::whatsapp::Update;

    fn contact(id: &str, name: &str) -> Contact {
        Contact {
            id: id.into(),
            name: name.into(),
        }
    }

    #[test]
    fn contacts_stand_below_their_letter() {
        let contacts = [
            contact("1", "😀 Cat"),
            contact("62812@s.whatsapp.net", "ana"),
            contact("3", "Budi"),
            contact("4", "Ana B"),
            contact("5", "+62 1"),
        ];
        let letters = |search: &str| -> Vec<(char, usize)> {
            sections(&contacts, search).iter().map(|(letter, found)| (*letter, found.len())).collect()
        };

        assert_eq!(letters(""), [('#', 2), ('A', 2), ('B', 1)]);
        assert_eq!(letters("628-12"), [('A', 1)]);
        assert_eq!(letters("bud"), [('B', 1)]);
    }

    #[test]
    fn a_chat_opens_only_for_the_number_that_was_asked_last() {
        let mut app = app_with_open_chat();
        let _ = app.update(Message::WhatsApp(Update::Connected));
        let _ = app.update(Message::NewChat(NewChatMessage::Open));

        if let Some(SidePage::NewChat(page)) = &mut app.side {
            page.looked_up = Some("+2".into());
        }

        let found = |wanted: &str, id: &str| {
            Message::NewChat(NewChatMessage::Found(wanted.into(), Ok(Some(id.into()))))
        };

        let _ = app.update(found("+1", "1@g.us"));
        assert_eq!(app.open_chat.as_ref().map(|chat| chat.id.as_str()), Some(FRIEND));

        let _ = app.update(found("+2", "2@s.whatsapp.net"));
        assert_eq!(app.open_chat.map(|chat| chat.id).as_deref(), Some("2@s.whatsapp.net"));
        assert!(app.side.is_none());
    }
}
