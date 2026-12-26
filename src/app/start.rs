use iced::{Task, clipboard};

use super::{App, Dialog, Layer, Message, PicturesMessage};

const INVITATION: &str = "Let's chat on WhatsApp! It's a fast, simple and secure app we can use to \
                          message and call each other for free. Get it at https://whatsapp.com/dl/";

// what the page offers while no chat is open
#[derive(Debug, Clone)]
pub enum StartMessage {
    SendDocument,
    SearchChat(String),
    // the id of the chat that gets the document
    SendTo(String),
    Invite,
}

impl App {
    pub(super) fn update_start(&mut self, message: StartMessage) -> Task<Message> {
        match message {
            StartMessage::SendDocument => {
                self.layer = Some(Layer::Dialog(Dialog::SendDocument(String::new())));
            }
            StartMessage::SearchChat(text) => {
                if let Some(Layer::Dialog(Dialog::SendDocument(search))) = &mut self.layer {
                    *search = text;
                }
            }
            StartMessage::SendTo(chat) => {
                self.layer = None;

                return Task::batch([
                    self.open(chat),
                    self.update_pictures(PicturesMessage::Choose),
                ]);
            }
            StartMessage::Invite => {
                self.show_toast("Invitation copied. Paste it wherever you reach your friend.");

                return clipboard::write(String::from(INVITATION));
            }
        }

        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::super::layers::tests::app_with_open_chat;
    use super::*;

    #[test]
    fn a_document_opens_the_chat_it_goes_to() {
        let mut app = app_with_open_chat();
        let chat = app.open_chat.take().expect("it is open").id;

        let _ = app.update(Message::Start(StartMessage::SendDocument));
        let _ = app.update(Message::Start(StartMessage::SearchChat("a".into())));
        assert!(matches!(&app.layer, Some(Layer::Dialog(Dialog::SendDocument(text))) if text == "a"));

        let _ = app.update(Message::Start(StartMessage::SendTo(chat.clone())));
        assert!(app.layer.is_none());
        assert_eq!(app.open_chat.expect("it is open").id, chat);
    }
}
