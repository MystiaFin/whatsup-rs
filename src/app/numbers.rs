use iced::{Point, Task, clipboard};

use super::{App, ContactMessage, Layer, Menu, Message};
use crate::phone::{country_code, format_phone};
use crate::store::OWN_NUMBER;

// a phone number that somebody wrote
#[derive(Debug, Clone)]
pub enum NumberMessage {
    // iced does not say where a link was clicked, so the bubble tells it before
    PressedAt(Point),
    // as it was written, only the plus and the digits
    Open(String),
    // digits with the country code
    Copy(String),
    Add(String),
}

impl App {
    pub(super) fn update_number(&mut self, message: NumberMessage) -> Task<Message> {
        match message {
            NumberMessage::PressedAt(place) => self.pressed_at = place,
            NumberMessage::Open(written) => {
                if let Some(digits) = self.whole_number(&written) {
                    self.layer = Some(Layer::Menu {
                        menu: Menu::Number(digits),
                        at: self.pressed_at.into(),
                    });
                }
            }
            NumberMessage::Copy(digits) => {
                self.layer = None;
                self.show_toast("Phone number copied");

                return clipboard::write(format_phone(&digits));
            }
            NumberMessage::Add(digits) => {
                let open = self.update_contact(ContactMessage::New);
                let fill = self.update_contact(ContactMessage::Number(format_phone(&digits)));

                return Task::batch([open, fill]);
            }
        }

        Task::none()
    }

    // a number with a zero in front belongs to my own country
    fn whole_number(&self, written: &str) -> Option<String> {
        if let Some(digits) = written.strip_prefix('+') {
            return Some(String::from(digits));
        }

        let own = self.store.setting(OWN_NUMBER).ok()??;

        Some(format!("{}{}", country_code(&own), written.strip_prefix('0')?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::SidePage;
    use crate::app::layers::tests::app_with_open_chat;

    #[test]
    fn a_local_number_gets_the_code_of_my_country() {
        let mut app = app_with_open_chat();
        assert_eq!(app.whole_number("0812"), None);

        app.store.set_setting(OWN_NUMBER, "6281200000000").unwrap();
        assert_eq!(app.whole_number("081200000001").as_deref(), Some("6281200000001"));
        assert_eq!(app.whole_number("+12025550143").as_deref(), Some("12025550143"));

        let _ = app.update(Message::Number(NumberMessage::Open("+12025550143".into())));
        assert!(matches!(&app.layer, Some(Layer::Menu { menu: Menu::Number(digits), .. }) if digits == "12025550143"));

        let _ = app.update(Message::Number(NumberMessage::Add("12025550143".into())));
        assert!(app.layer.is_none());
        assert!(matches!(&app.side, Some(SidePage::Contact(form)) if form.number == "+1 202-555-0143" && form.id.is_none()));
    }
}
