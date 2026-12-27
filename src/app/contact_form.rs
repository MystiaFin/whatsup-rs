use iced::Task;
use iced::widget::operation;

use super::{App, Message, SidePage};
use crate::phone::format_phone;
use crate::whatsapp::{self, ContactToSave, read_number};

pub const FIRST_NAME: &str = "first name";

// a contact that is new, or one whose name changes
pub struct ContactForm {
    // none for a new one
    pub id: Option<String>,
    pub first_name: String,
    pub last_name: String,
    pub number: String,
    pub is_on_phone: bool,
    pub is_saving: bool,
}

#[derive(Debug, Clone)]
pub enum ContactMessage {
    New,
    // the id of someone
    Edit(String),
    FirstName(String),
    LastName(String),
    Number(String),
    OnPhone(bool),
    Save,
    // none when the number is not on whatsapp
    Saved(Result<Option<String>, String>),
}

impl App {
    pub(super) fn update_contact(&mut self, message: ContactMessage) -> Task<Message> {
        match message {
            ContactMessage::New => return self.show_contact_form(None),
            ContactMessage::Edit(id) => return self.show_contact_form(Some(id)),
            ContactMessage::Save => return self.save_contact(),
            _ => {}
        }

        let Some(SidePage::Contact(form)) = &mut self.side else {
            return Task::none();
        };

        match message {
            ContactMessage::FirstName(text) => form.first_name = text,
            ContactMessage::LastName(text) => form.last_name = text,
            ContactMessage::Number(text) => form.number = text,
            ContactMessage::OnPhone(is_on_phone) => form.is_on_phone = is_on_phone,
            ContactMessage::Saved(result) => return self.finish_contact(result),
            _ => {}
        }

        Task::none()
    }

    // whatsapp only keeps names for people whose number is known
    pub fn can_name(&self, id: &str) -> bool {
        id.ends_with("@s.whatsapp.net") && self.own_id.as_deref() != Some(id)
    }

    fn show_contact_form(&mut self, id: Option<String>) -> Task<Message> {
        let name = match &id {
            Some(id) => self.store.saved_name(id).unwrap_or_default().unwrap_or_default(),
            None => String::new(),
        };
        let (first_name, last_name) = name.split_once(' ').unwrap_or((&name, ""));
        let number = id.as_ref().and_then(|id| id.split('@').next());

        self.layer = None;
        self.chat_selection = None;
        self.side = Some(SidePage::Contact(ContactForm {
            first_name: String::from(first_name),
            last_name: String::from(last_name),
            number: number.map(format_phone).unwrap_or_default(),
            is_on_phone: true,
            is_saving: false,
            id,
        }));

        operation::focus(FIRST_NAME)
    }

    fn save_contact(&mut self) -> Task<Message> {
        let client = self.online_client();

        let Some(SidePage::Contact(form)) = &mut self.side else {
            return Task::none();
        };

        if form.is_saving || form.first_name.trim().is_empty() {
            return Task::none();
        }

        let Some(digits) = read_number(&form.number) else {
            self.show_toast("Enter the whole number with its country code");

            return Task::none();
        };

        let Some(client) = client else {
            return self.say_offline();
        };

        form.is_saving = true;

        let known_id = form.id.clone();
        let contact = ContactToSave {
            id: String::new(),
            first_name: String::from(form.first_name.trim()),
            last_name: String::from(form.last_name.trim()),
            is_on_phone: form.is_on_phone,
        };
        let store = self.store.clone();

        let save = async move {
            let id = match known_id {
                Some(id) => Some(id),
                None => whatsapp::find_number(client.clone(), store.clone(), digits).await?,
            };

            let Some(id) = id else {
                return Ok(None);
            };

            let contact = ContactToSave {
                id: id.clone(),
                ..contact
            };

            whatsapp::save_contact(client, store, contact).await?;

            Ok(Some(id))
        };

        Task::perform(save, |result| Message::Contact(ContactMessage::Saved(result)))
    }

    fn finish_contact(&mut self, result: Result<Option<String>, String>) -> Task<Message> {
        if let Some(SidePage::Contact(form)) = &mut self.side {
            form.is_saving = false;
        }

        match result {
            Ok(Some(_id)) => {
                self.leave_side_page();
                self.reload();
                self.show_toast("Contact saved");
            }
            Ok(None) => self.show_toast("This number is not on WhatsApp"),
            Err(error) => self.show_failure("The contact could not be saved", error),
        }

        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::layers::tests::{FRIEND, app_with_open_chat};

    #[test]
    fn a_name_is_taken_apart_to_change_it() {
        let mut app = app_with_open_chat();
        app.store.set_full_name(FRIEND, "Ana Example Sample").expect("failed to name");
        let _ = app.update(Message::Contact(ContactMessage::Edit(FRIEND.into())));

        let Some(SidePage::Contact(form)) = &app.side else {
            panic!("the page is open");
        };
        assert_eq!(form.first_name, "Ana");
        assert_eq!(form.last_name, "Example Sample");
        assert_eq!(form.number, "+1");
        assert!(!app.can_name("5@lid"));
    }
}
