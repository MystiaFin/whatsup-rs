use std::sync::atomic::AtomicBool;

use iced::widget::image::Handle;
use iced::{Size, Task};

use super::photos::decode_apart;
use super::{App, Message};
use crate::picture;
use crate::store::{Kind, Store};
use crate::whatsapp::{MediaRequest, quoted_thumbnail};

// at the right end of the box, as high as the box
pub const QUOTE_PICTURE: Size = Size::new(60.0, 83.0);
const RADIUS: f32 = 6.0;

#[derive(Debug, Clone)]
pub enum QuoteMessage {
    // it came on screen
    Show {
        chat: String,
        id: String,
        // the message that answers, it has a small copy of the picture
        carrier: Option<String>,
    },
    // none when there is no picture anywhere
    Loaded(String, Option<Handle>),
}

impl App {
    pub(super) fn update_quote(&mut self, message: QuoteMessage) -> Task<Message> {
        let (chat, id, carrier) = match message {
            QuoteMessage::Show { id, .. } if self.quote_pictures.contains_key(&id) => return Task::none(),
            QuoteMessage::Show { chat, id, carrier } => (chat, id, carrier),
            QuoteMessage::Loaded(id, picture) => {
                self.quote_pictures.insert(id, picture);

                return Task::none();
            }
        };

        let request = self.media_request_in(chat, &id, false);
        let scale = self.appearance.scale;
        let decode = decode_apart(move |_: &AtomicBool| {
            let file = find_picture(&request, carrier.as_deref()).ok_or("there is no picture")?;

            picture::decode_quoted(&file, QUOTE_PICTURE, RADIUS, scale)
        });

        Task::perform(decode, move |picture| {
            Message::Quote(QuoteMessage::Loaded(id.clone(), picture.ok()))
        })
    }
}

// the file itself, the small copy that came with it, or the one inside the answer. nothing
// is downloaded for a quote
fn find_picture(original: &MediaRequest, carrier: Option<&str>) -> Option<Vec<u8>> {
    read_original(original)
        .or_else(|| original.thumbnail())
        .or_else(|| read_carried(&original.store, &original.chat, carrier?))
}

fn read_original(original: &MediaRequest) -> Option<Vec<u8>> {
    let source = original.source().ok()?;

    if !matches!(source.kind, Kind::Photo | Kind::Sticker) {
        return None;
    }

    std::fs::read(source.path?).ok()
}

fn read_carried(store: &Store, chat: &str, carrier: &str) -> Option<Vec<u8>> {
    let proto = store.original(chat, carrier).ok()??.proto?;

    quoted_thumbnail(&proto)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{NewMessage, Quote};
    use std::path::Path;
    use std::sync::Arc;
    use whatsapp_rust::prelude::{MessageField, ProtoMessage, wa};

    const FRIEND: &str = "1@s.whatsapp.net";

    // an answer to a video that is not stored
    fn add_answer(store: &Store, id: &str, thumbnail: Option<Vec<u8>>) {
        let mut video = wa::message::VideoMessage::default();
        video.seconds = Some(31);
        video.jpeg_thumbnail = thumbnail;

        let mut quoted = wa::Message::default();
        quoted.video_message = MessageField::some(video);

        let mut context = wa::ContextInfo::default();
        context.quoted_message = MessageField::some(quoted);

        let mut words = wa::message::ExtendedTextMessage::default();
        words.text = Some("nice".into());
        words.context_info = MessageField::some(context);

        let mut answer = wa::Message::default();
        answer.extended_text_message = MessageField::some(words);

        store
            .add_message(&NewMessage {
                chat: FRIEND.into(),
                id: id.into(),
                sender: FRIEND.into(),
                text: "nice".into(),
                proto: Some(answer.encode_to_vec()),
                quote: Some(Quote { id: "gone".into(), sender: "me".into(), text: "Video".into() }),
                ..NewMessage::default()
            })
            .unwrap();
    }

    #[test]
    fn an_answer_brings_the_picture_of_a_lost_message() {
        let store = Arc::new(Store::open(Path::new(":memory:")).unwrap());
        add_answer(&store, "with", Some(vec![7]));
        add_answer(&store, "without", None);

        let request = MediaRequest {
            client: None,
            store: store.clone(),
            chat: FRIEND.into(),
            id: "gone".into(),
            is_wanted: false,
        };

        assert_eq!(find_picture(&request, Some("with")), Some(vec![7]));
        assert_eq!(find_picture(&request, Some("without")), None);
        assert_eq!(find_picture(&request, None), None);

        for message in store.messages(FRIEND, 9, None).unwrap() {
            let quote = message.quote.unwrap();

            assert_eq!((quote.kind, quote.seconds), (Kind::Video, Some(31)));
        }
    }
}
