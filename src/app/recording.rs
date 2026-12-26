use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use iced::{Subscription, Task};

use super::{App, Draft, Message, Purpose};
use crate::media::recording::Recording;
use crate::whatsapp;

const STEP: Duration = Duration::from_millis(100);

// a voice message for the open chat, it only starts with a click
pub struct NewVoice {
    pub(super) chat: String,
    number: u64,
    // none until the microphone is open
    pub recording: Option<Recording>,
}

#[derive(Debug, Clone)]
pub enum RecordingMessage {
    Start,
    // the number of the recording
    Started(u64, Result<StartedRecording, String>),
    Cancel,
    Send,
    Step,
}

// taken out once, the lock is for iced's messages
#[derive(Clone)]
pub struct StartedRecording(Arc<Mutex<Option<Recording>>>);

impl StartedRecording {
    pub fn new(recording: Recording) -> Self {
        Self(Arc::new(Mutex::new(Some(recording))))
    }

    fn take(&self) -> Option<Recording> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

impl std::fmt::Debug for StartedRecording {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("StartedRecording")
    }
}

impl App {
    pub(super) fn update_recording(&mut self, message: RecordingMessage) -> Task<Message> {
        match message {
            RecordingMessage::Start => return self.start_recording(),
            RecordingMessage::Started(number, result) => self.finish_starting(number, result),
            RecordingMessage::Cancel => self.new_voice = None,
            RecordingMessage::Send => return self.send_voice(),
            // the view is drawn again after every message
            RecordingMessage::Step => {}
        }

        Task::none()
    }

    // the microphone never stays open when its line cannot be seen
    pub(super) fn stop_hidden_recording(&mut self) {
        let Some(voice) = &self.new_voice else {
            return;
        };

        let is_in_open_chat = self
            .open_chat
            .as_ref()
            .is_some_and(|chat| chat.id == voice.chat);

        if !is_in_open_chat || !self.shows_writing_line() {
            self.new_voice = None;
        }
    }

    // the field and the recording stand in the same place, nothing else may be there or
    // cover the chat
    fn shows_writing_line(&self) -> bool {
        let Some(chat) = &self.open_chat else {
            return false;
        };

        chat.selection.is_none()
            && self.viewer.is_none()
            && self.picture_page().is_none()
            && self.can_write()
            && self.is_blocked(&chat.id) != Some(true)
    }

    pub(super) fn watch_recording(&self) -> Subscription<Message> {
        if self.new_voice.is_none() {
            return Subscription::none();
        }

        iced::time::every(STEP).map(|_now| Message::Recording(RecordingMessage::Step))
    }

    fn start_recording(&mut self) -> Task<Message> {
        let Some(chat) = &self.open_chat else {
            return Task::none();
        };

        if self.new_voice.is_some() || !self.shows_writing_line() {
            return Task::none();
        }

        self.recording_count += 1;

        let number = self.recording_count;
        self.new_voice = Some(NewVoice {
            chat: chat.id.clone(),
            number,
            recording: None,
        });
        // it would be heard in the recording
        self.pause_sound();

        let start = async {
            tokio::task::spawn_blocking(Recording::start)
                .await
                .map_err(|error| error.to_string())?
                .map(StartedRecording::new)
        };

        Task::perform(start, move |result| {
            Message::Recording(RecordingMessage::Started(number, result))
        })
    }

    fn finish_starting(&mut self, number: u64, result: Result<StartedRecording, String>) {
        // cancelled by now, dropping it closes the microphone
        let Some(voice) = self
            .new_voice
            .as_mut()
            .filter(|voice| voice.number == number)
        else {
            if let Ok(started) = result {
                started.take();
            }

            return;
        };

        match result {
            Ok(started) => voice.recording = started.take(),
            Err(error) => {
                self.new_voice = None;
                self.show_failure("The microphone could not be used", error);
            }
        }
    }

    fn send_voice(&mut self) -> Task<Message> {
        const FAILURE: &str = "The voice message could not be sent";

        let Some(voice) = &mut self.new_voice else {
            return Task::none();
        };

        let Some(recording) = &mut voice.recording else {
            return Task::none();
        };

        let chat = voice.chat.clone();
        let file = match recording.finish() {
            Ok(file) => file,
            Err(error) => {
                self.new_voice = None;
                self.show_failure(FAILURE, error);

                return Task::none();
            }
        };

        let answers = self.drafts.get(&chat).and_then(Draft::answered_place);

        // the recording stays for another try
        if let Err(error) = whatsapp::write_voice(&self.store, &chat, &file, answers) {
            self.show_failure(FAILURE, error);

            return Task::none();
        }

        self.new_voice = None;

        if let Some(draft) = self.drafts.get_mut(&chat)
            && matches!(draft.purpose, Purpose::Answer(_))
        {
            draft.purpose = Purpose::NewMessage;
        }

        Task::batch([self.show_newest(), self.send_next(chat)])
    }
}

#[cfg(test)]
mod tests {
    use super::super::layers::tests::{FRIEND, app_with_open_chat};
    use super::*;
    use crate::app::{ChatMessage, MessageAction, ViewerMessage};
    use crate::store::{Kind, Media, NewMessage};

    fn send(app: &mut App, message: RecordingMessage) {
        let _ = app.update(Message::Recording(message));
    }

    fn record(app: &mut App) {
        send(app, RecordingMessage::Start);

        let recording = StartedRecording::new(Recording::made_up(&[0.1; 48_000]));
        send(app, RecordingMessage::Started(app.recording_count, Ok(recording)));
    }

    #[test]
    fn a_recorded_voice_message_is_sent() {
        crate::paths::create_data_dirs().expect("failed to create the folders");

        let mut app = app_with_open_chat();
        record(&mut app);
        send(&mut app, RecordingMessage::Send);
        assert!(app.new_voice.is_none());

        let chat = app.open_chat.as_ref().expect("it is open");
        let message = chat.messages.last().expect("it was added");
        assert_eq!((message.kind, message.facts.seconds), (Kind::Voice, Some(1)));

        let source = app.media_request(&message.id, true).expect("a chat is open").source();
        std::fs::remove_file(source.expect("it is stored").path.expect("it has a file"))
            .expect("failed to remove");
    }

    #[test]
    fn the_microphone_closes_with_its_chat() {
        let mut app = app_with_open_chat();
        record(&mut app);
        assert!(app.new_voice.is_some());

        let _ = app.update(Message::Escape);
        assert!(app.new_voice.is_none());
        assert!(app.open_chat.is_some());

        // stopped before the microphone was open
        send(&mut app, RecordingMessage::Start);
        app.close_chat();
        send(&mut app, RecordingMessage::Step);
        assert!(app.new_voice.is_none());

        let late = StartedRecording::new(Recording::made_up(&[0.1; 48_000]));
        let number = app.recording_count;
        send(&mut app, RecordingMessage::Started(number, Ok(late.clone())));
        assert!(app.new_voice.is_none() && late.take().is_none());

        assert!(app.store.chats().expect("failed to read").iter().any(|chat| chat.id == FRIEND));
    }

    #[test]
    fn the_microphone_closes_when_its_line_is_covered() {
        let photo = NewMessage {
            chat: FRIEND.into(),
            id: "photo".into(),
            kind: Kind::Photo,
            media: Some(Media {
                proto: Some(Vec::new()),
                ..Media::default()
            }),
            ..NewMessage::default()
        };
        let covers = [
            Message::Act("m1".into(), MessageAction::Select),
            Message::Viewer(ViewerMessage::Open("photo".into())),
        ];

        for cover in covers {
            let mut app = app_with_open_chat();
            app.store.add_message(&photo).expect("failed to add");
            app.reload();
            record(&mut app);
            assert!(app.new_voice.is_some());

            let _ = app.update(cover.clone());
            assert!(app.new_voice.is_none(), "{cover:?}");
        }
    }

    #[test]
    fn the_microphone_closes_when_i_am_removed_from_the_group() {
        const GROUP: &str = "7@g.us";

        let mut app = app_with_open_chat();
        app.store
            .add_message(&NewMessage {
                chat: GROUP.into(),
                id: "g1".into(),
                ..NewMessage::default()
            })
            .expect("failed to add");
        app.reload();
        let _ = app.update(Message::Chat(ChatMessage::Open(GROUP.into())));
        record(&mut app);
        assert!(app.new_voice.is_some());

        app.store.set_left(GROUP, true).expect("failed to leave");
        app.reload();
        send(&mut app, RecordingMessage::Step);
        assert!(app.new_voice.is_none());
    }

    #[test]
    fn a_recording_follows_its_chat_to_the_phone_number() {
        const LID: &str = "9@lid";
        const PHONE: &str = "9@s.whatsapp.net";

        let mut app = app_with_open_chat();
        app.store
            .add_message(&NewMessage {
                chat: LID.into(),
                id: "l1".into(),
                ..NewMessage::default()
            })
            .expect("failed to add");
        app.reload();
        let _ = app.update(Message::Chat(ChatMessage::Open(LID.into())));
        record(&mut app);

        app.store.link_ids(LID, PHONE).expect("failed to link");
        app.reload();
        send(&mut app, RecordingMessage::Step);
        assert!(app.new_voice.as_ref().is_some_and(|voice| voice.chat == PHONE));
    }

    #[test]
    fn a_recording_that_could_not_be_stored_can_be_sent_again() {
        crate::paths::create_data_dirs().expect("failed to create the folders");

        let mut app = app_with_open_chat();
        let _ = app.update(Message::Act("m1".into(), MessageAction::Reply));
        record(&mut app);

        // what it answers is gone, so it cannot be written
        if let Some(Purpose::Answer(answer)) = app.draft_mut().map(|draft| &mut draft.purpose) {
            answer.place.id = String::from("gone");
        }

        send(&mut app, RecordingMessage::Send);
        assert!(app.new_voice.is_some());

        if let Some(draft) = app.draft_mut() {
            draft.purpose = Purpose::NewMessage;
        }

        send(&mut app, RecordingMessage::Send);
        assert!(app.new_voice.is_none());

        let chat = app.open_chat.as_ref().expect("it is open");
        let message = chat.messages.last().expect("it was added");
        assert_eq!((message.kind, message.facts.seconds), (Kind::Voice, Some(1)));

        let source = app.media_request(&message.id, true).expect("a chat is open").source();
        std::fs::remove_file(source.expect("it is stored").path.expect("it has a file"))
            .expect("failed to remove");
    }
}
