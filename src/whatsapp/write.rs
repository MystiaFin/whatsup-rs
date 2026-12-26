use std::error::Error;
use std::path::Path;
use std::sync::Arc;

use whatsapp_rust::prelude::{MessageBuilderExt, MessageField, wa};
use whatsapp_rust::wacore::request::RequestUtils;

use super::content::{self, Content};
use super::message::{answer, text_with_context};
use super::new_file::{Prepared, describe};
use crate::media::recording::Voice;
use crate::paths;
use crate::store::{ME, NewMessage, Quote, Status, Store};

pub(super) type Problem = Box<dyn Error + Send + Sync>;

/*
 * a new message is only written into the store here, with everything that is needed to
 * send it. outbox.rs sends it as soon as there is a connection, also after a restart
 */
#[derive(Debug)]
pub struct TextToSend {
    pub chat: String,
    pub text: String,
    pub answers: Option<MessagePlace>,
}

pub struct FileToSend {
    pub chat: String,
    pub file: Arc<Prepared>,
    // empty for none
    pub caption: String,
    pub answers: Option<MessagePlace>,
}

// the message that is answered can be in another chat
#[derive(Debug, Clone, PartialEq)]
pub struct MessagePlace {
    pub chat: String,
    pub id: String,
}

pub fn write_text(store: &Store, outgoing: TextToSend) -> Result<(), Problem> {
    let TextToSend {
        chat,
        text,
        answers,
    } = outgoing;

    let Some(answered) = answers else {
        add_unsent(store, &chat, &wa::Message::text(text), None)?;

        return Ok(());
    };

    let answered = answer(store, &answered.chat, &answered.id, &chat.parse()?)?;
    let message = text_with_context(text, answered.context);

    add_unsent(store, &chat, &message, Some(answered.quote))?;

    Ok(())
}

// waits for the disk, but then nothing that is written afterwards can come first
pub fn write_file(store: &Store, outgoing: FileToSend) -> Result<(), Problem> {
    let FileToSend {
        chat,
        file,
        caption,
        answers,
    } = outgoing;

    let answered = find_answered(store, &chat, answers)?;
    let (context, quote) = (answered.context, answered.quote);
    let caption = (!caption.is_empty()).then_some(caption);
    let id = new_id();

    match &*file {
        Prepared::Photo(photo) => {
            let message = describe::photo(photo, caption, context);
            let path = paths::media_file(&chat, &id, "jpg");
            std::fs::write(&path, &photo.jpeg)?;

            add_with_file(store, &chat, &id, &message, quote, &path)
        }
        Prepared::File(file) => {
            let message = describe::file(file, caption, context);
            let path = paths::media_file(&chat, &id, &file.extension);
            // the prepared one stays, for another try when the message cannot be stored
            std::fs::hard_link(&file.copy.0, &path)
                .or_else(|_| std::fs::copy(&file.copy.0, &path).map(|_size| ()))?;

            add_with_file(store, &chat, &id, &message, quote, &path)
        }
    }
}

pub fn write_voice(
    store: &Store,
    chat: &str,
    voice: &Voice,
    answers: Option<MessagePlace>,
) -> Result<(), Problem> {
    let answered = find_answered(store, chat, answers)?;
    let message = describe::voice(voice, answered.context);

    let id = new_id();
    let path = paths::media_file(chat, &id, "ogg");
    std::fs::write(&path, &voice.file)?;

    add_with_file(store, chat, &id, &message, answered.quote, &path)
}

#[derive(Default)]
struct Answer {
    context: MessageField<wa::ContextInfo>,
    quote: Option<Quote>,
}

fn find_answered(
    store: &Store,
    chat: &str,
    answers: Option<MessagePlace>,
) -> Result<Answer, Problem> {
    let Some(place) = answers else {
        return Ok(Answer::default());
    };

    let answered = answer(store, &place.chat, &place.id, &chat.parse()?)?;

    Ok(Answer {
        context: MessageField::some(answered.context),
        quote: Some(answered.quote),
    })
}

// the file is there before the message, which could never be sent without it
fn add_with_file(
    store: &Store,
    chat: &str,
    id: &str,
    message: &wa::Message,
    quote: Option<Quote>,
    path: &Path,
) -> Result<(), Problem> {
    let added = add_with_id(store, chat, id, message, quote, Some(path));

    if added.is_err() {
        let _ = std::fs::remove_file(path);
    }

    added
}

// returns the id of the new message
pub(super) fn add_unsent(
    store: &Store,
    chat: &str,
    message: &wa::Message,
    quote: Option<Quote>,
) -> Result<String, Problem> {
    let id = new_id();
    add_with_id(store, chat, &id, message, quote, None)?;

    Ok(id)
}

fn add_with_id(
    store: &Store,
    chat: &str,
    id: &str,
    message: &wa::Message,
    quote: Option<Quote>,
    file: Option<&Path>,
) -> Result<(), Problem> {
    let Content::Show(shown) = content::read(message) else {
        return Err("This message cannot be sent".into());
    };

    let now = chrono::Utc::now().timestamp();
    let content = content::to_store(message, shown, now);

    store.add_message(&NewMessage {
        chat: String::from(chat),
        id: String::from(id),
        sender: String::from(ME),
        from_me: true,
        status: Status::Sending,
        // the one that is read from the message does not know who i am
        quote: quote.or(content.quote),
        // the time only runs once it is sent
        expires_at: None,
        ..content
    })?;

    if let Some(file) = file {
        store.set_media_path(chat, id, file)?;
    }

    Ok(())
}

fn new_id() -> String {
    RequestUtils::message_id_at(None, chrono::Utc::now().timestamp().unsigned_abs())
}

#[cfg(test)]
mod tests {
    use super::super::media::PictureSource;
    use super::super::message::{load_original, rebuild};
    use super::super::new_file::prepare;
    use super::*;
    use crate::media::movie::tests::sample;
    use crate::store::Kind;

    const FRIEND: &str = "1@s.whatsapp.net";

    fn send(store: &Store, path: &Path, caption: &str) -> crate::store::Message {
        let file = prepare(PictureSource::File(path.to_path_buf())).unwrap();
        let outgoing = FileToSend {
            chat: FRIEND.into(),
            file: Arc::new(file),
            caption: caption.into(),
            answers: None,
        };

        write_file(store, outgoing).unwrap();

        store.messages(FRIEND, 10, None).unwrap().pop().unwrap()
    }

    fn check_file(store: &Store, message: &crate::store::Message, original: &Path) {
        let stored = load_original(store, FRIEND, &message.id).unwrap();
        let path = stored.media_path.unwrap();

        assert_eq!(std::fs::read(&path).unwrap(), std::fs::read(original).unwrap());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_file_is_sent_as_what_it_is() {
        crate::paths::create_data_dirs().unwrap();
        let store = Store::open(Path::new(":memory:")).unwrap();

        let video = send(&store, &sample("clip.mp4"), "look");
        assert_eq!((video.kind, video.text.as_str()), (Kind::Video, "look"));
        assert_eq!(video.media_size, Some((64, 48)));
        assert_eq!(video.facts.seconds, Some(2));
        // it was written again on the way
        let stored = load_original(&store, FRIEND, &video.id).unwrap();
        std::fs::remove_file(stored.media_path.unwrap()).unwrap();

        let sound = send(&store, &sample("tone.mp3"), "");
        assert_eq!(sound.kind, Kind::Audio);
        check_file(&store, &sound, &sample("tone.mp3"));

        // cut off, so nobody could play it
        let folder = std::env::temp_dir().join(format!("whatsup-rs-send-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let broken = folder.join("Broken film.mp4");
        std::fs::write(&broken, b"nothing").unwrap();

        let document = send(&store, &broken, "the plan");
        assert_eq!((document.kind, document.text.as_str()), (Kind::Document, "the plan"));
        assert_eq!(document.facts.name.as_deref(), Some("Broken film.mp4"));

        // the words of a document need another message around it
        let original = load_original(&store, FRIEND, &document.id).unwrap();
        let message = rebuild(&original).unwrap();
        assert!(message.document_with_caption_message.is_set());
        check_file(&store, &document, &broken);

        assert!(prepare(PictureSource::File(folder.clone())).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_voice_message_keeps_its_wave() {
        crate::paths::create_data_dirs().unwrap();
        let store = Store::open(Path::new(":memory:")).unwrap();
        let voice = Voice {
            file: vec![1, 2, 3],
            seconds: 7,
            wave: vec![50; 64],
        };

        write_voice(&store, FRIEND, &voice, None).unwrap();

        let message = store.messages(FRIEND, 10, None).unwrap().pop().unwrap();
        assert_eq!(message.kind, Kind::Voice);
        assert_eq!(message.facts.seconds, Some(7));
        assert_eq!(message.facts.wave, Some(vec![50; 64]));

        let path = load_original(&store, FRIEND, &message.id).unwrap().media_path.unwrap();
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_file_can_be_sent_again_after_the_store_failed() {
        crate::paths::create_data_dirs().unwrap();

        let database = std::env::temp_dir().join(format!("whatsup-rs-full-{}", std::process::id()));
        let store = Store::open(&database).unwrap();
        let other = rusqlite::Connection::open(&database).unwrap();
        let refuse = "CREATE TRIGGER full BEFORE INSERT ON messages
                      BEGIN SELECT RAISE(ABORT, 'full'); END";
        other.execute_batch(refuse).unwrap();

        let file = Arc::new(prepare(PictureSource::File(sample("tone.mp3"))).unwrap());
        let outgoing = || FileToSend {
            chat: FRIEND.into(),
            file: file.clone(),
            caption: String::new(),
            answers: None,
        };
        assert!(write_file(&store, outgoing()).is_err());

        other.execute_batch("DROP TRIGGER full").unwrap();
        write_file(&store, outgoing()).unwrap();

        // the prepared copy goes away, the one of the message stays
        drop(file);
        let message = store.messages(FRIEND, 10, None).unwrap().pop().unwrap();
        check_file(&store, &message, &sample("tone.mp3"));

        for end in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{end}", database.display()));
        }
    }
}
