use std::path::PathBuf;
use std::time::Duration;

use iced::{Subscription, Task};

use super::{App, Message};
use crate::media::playback::{Playback, Settings, State};
use crate::store::{self, Kind};
use crate::whatsapp::{self, MediaProblem};

// the bars of a wave are filled this often
const STEP: Duration = Duration::from_millis(100);
const SPEEDS: [f32; 3] = [1.0, 1.5, 2.0];

// the slowest again after the fastest
pub(super) fn next_speed(speed: f32) -> f32 {
    let place = SPEEDS.iter().position(|other| *other == speed);

    SPEEDS[place.map_or(0, |place| (place + 1) % SPEEDS.len())]
}

// the one voice message or sound that plays, also while another chat is open
pub struct PlayingSound {
    pub chat: String,
    pub id: String,
    // who says it, or what the sound is
    pub title: String,
    is_voice: bool,
    // from the message, not every file knows it
    seconds: f64,
    // none until the file is here
    playback: Option<Playback>,
    // the last place it was told to go to
    starts_at: f64,
    // it moved on from there, and its sender knows
    is_heard: bool,
}

#[derive(Debug, Clone)]
pub enum SoundMessage {
    // the id is that of a message in the open chat. plays or pauses
    Press(String),
    // with a place in it, 0 to 1
    Seek(String, f32),
    // the chat, the message and where its file is
    Loaded(String, String, Result<PathBuf, MediaProblem>),
    ChangeSpeed,
    PressPlaying,
    Stop,
    Step,
}

impl PlayingSound {
    pub fn is_playing(&self) -> bool {
        let state = self.playback.as_ref().map(Playback::state);

        // it begins as soon as the file is here
        state.is_none_or(|state| state == State::Playing)
    }

    // in seconds
    pub fn position(&self) -> f64 {
        self.playback
            .as_ref()
            .map_or(self.starts_at, |playback| playback.position().seconds())
    }

    pub fn seconds(&self) -> f64 {
        let known = self.playback.as_ref().and_then(Playback::seconds);

        known.unwrap_or(self.seconds)
    }
}

impl App {
    pub(super) fn update_sound(&mut self, message: SoundMessage) -> Task<Message> {
        match message {
            SoundMessage::Press(id) if self.playing_sound(&id).is_none() => {
                return self.start_sound(&id, 0.0);
            }
            SoundMessage::Press(_) | SoundMessage::PressPlaying => {
                if self.sound.as_ref().is_some_and(PlayingSound::is_playing) {
                    self.pause_sound();
                } else if let Some(playback) = self.playback() {
                    playback.play();
                }
            }
            SoundMessage::Seek(id, share) => return self.seek_sound(&id, share),
            SoundMessage::Loaded(chat, id, result) => {
                self.finish_loading_sound(&chat, &id, result);
            }
            SoundMessage::ChangeSpeed => self.change_speed(),
            SoundMessage::Stop => self.sound = None,
            SoundMessage::Step => return self.follow_sound(),
        }

        Task::none()
    }

    // none unless this message of the open chat plays or is paused
    pub fn playing_sound(&self, id: &str) -> Option<&PlayingSound> {
        let chat = self.open_chat.as_ref()?;

        self.sound
            .as_ref()
            .filter(|sound| sound.id == id && sound.chat == chat.id)
    }

    pub(super) fn pause_sound(&mut self) {
        match self.sound.as_ref().map(|sound| &sound.playback) {
            Some(Some(playback)) => playback.pause(),
            // it would start as soon as its file is here
            Some(None) => self.sound = None,
            None => {}
        }
    }

    // none while it loads
    fn playback(&self) -> Option<&Playback> {
        self.sound.as_ref()?.playback.as_ref()
    }

    // nothing wakes the app up while it is quiet
    pub(super) fn watch_sound(&self) -> Subscription<Message> {
        if self.sound.as_ref().is_none_or(|sound| !sound.is_playing()) {
            return Subscription::none();
        }

        iced::time::every(STEP).map(|_now| Message::Sound(SoundMessage::Step))
    }

    fn start_sound(&mut self, id: &str, starts_at: f64) -> Task<Message> {
        let (Some(chat), Some(message)) = (&self.open_chat, self.message(id)) else {
            return Task::none();
        };

        let chat = chat.id.clone();
        let message = message.clone();

        self.play_message(chat, &message, starts_at)
    }

    fn play_message(&mut self, chat: String, message: &store::Message, starts_at: f64) -> Task<Message> {
        let is_voice = message.kind == Kind::Voice;
        let title = match (is_voice, message.from_me) {
            (true, true) => "You",
            (true, false) => message.sender_name.as_str(),
            (false, _) => super::title(message),
        };

        // the one before it stops here
        self.sound = Some(PlayingSound {
            chat: chat.clone(),
            id: message.id.clone(),
            title: String::from(title),
            is_voice,
            seconds: message.facts.seconds.map_or(0.0, f64::from),
            playback: None,
            starts_at,
            is_heard: false,
        });

        let request = self.media_request_in(chat.clone(), &message.id, true);
        let id = message.id.clone();
        let load = async move { request.load_file().await };

        Task::perform(load, move |result| {
            Message::Sound(SoundMessage::Loaded(chat.clone(), id.clone(), result))
        })
    }

    fn finish_loading_sound(
        &mut self,
        chat: &str,
        id: &str,
        result: Result<PathBuf, MediaProblem>,
    ) {
        let speed = self.sound_speed;

        // another one was started in the meantime, or the same one twice
        let Some(sound) = self
            .sound
            .as_mut()
            .filter(|sound| sound.chat == chat && sound.id == id && sound.playback.is_none())
        else {
            return;
        };

        let path = match result {
            Ok(path) => path,
            Err(problem) => {
                log::warn!("failed to load a sound: {problem:?}");
                self.sound = None;
                self.show_toast("Could not load the sound");

                return;
            }
        };

        let settings = Settings {
            speed: if sound.is_voice { speed } else { 1.0 },
            ..Settings::default()
        };
        let playback = Playback::start(path, settings);

        if sound.starts_at > 0.0 {
            playback.seek(sound.starts_at);
        }

        sound.playback = Some(playback);
    }

    // the microphone turns blue, also for the one who spoke
    fn mark_heard(&mut self, chat: &str, id: &str) -> Task<Message> {
        let is_new = match self.store.message(chat, id) {
            Ok(message) => message.is_some_and(|message| !message.from_me && !message.is_played),
            Err(error) => {
                log::error!("failed to read a voice message: {error}");

                false
            }
        };

        if !is_new {
            return Task::none();
        }

        if let Err(error) = self.store.set_played(chat, id, false) {
            log::error!("failed to mark a voice message as heard: {error}");
        }

        self.reload();

        let Some(client) = self.online_client() else {
            return Task::none();
        };

        let tell =
            whatsapp::mark_played(client, self.store.clone(), String::from(chat), String::from(id));

        Task::perform(tell, |()| Message::Nothing)
    }

    fn seek_sound(&mut self, id: &str, share: f32) -> Task<Message> {
        let share = f64::from(share.clamp(0.0, 1.0));

        if self.playing_sound(id).is_some()
            && let Some(sound) = &mut self.sound
        {
            sound.starts_at = share * sound.seconds();

            if let Some(playback) = &sound.playback {
                playback.seek(sound.starts_at);
            }

            return Task::none();
        }

        let seconds = self
            .message(id)
            .and_then(|message| message.facts.seconds)
            .map_or(0.0, f64::from);

        self.start_sound(id, share * seconds)
    }

    fn change_speed(&mut self) {
        self.sound_speed = next_speed(self.sound_speed);

        if let Some(playback) = self.playback() {
            playback.set(Settings {
                speed: self.sound_speed,
                ..Settings::default()
            });
        }
    }

    fn follow_sound(&mut self) -> Task<Message> {
        // first, it is gone when it is over
        let tell = self.notice_heard();

        Task::batch([tell, self.play_on()])
    }

    // a voice message counts as heard once something came out of the speaker
    fn notice_heard(&mut self) -> Task<Message> {
        let Some(sound) = &mut self.sound else {
            return Task::none();
        };

        if !sound.is_voice || sound.is_heard || sound.position() <= sound.starts_at {
            return Task::none();
        }

        sound.is_heard = true;

        let (chat, id) = (sound.chat.clone(), sound.id.clone());

        self.mark_heard(&chat, &id)
    }

    // when it is over, the next voice message follows
    fn play_on(&mut self) -> Task<Message> {
        let Some(sound) = &self.sound else {
            return Task::none();
        };

        match sound.playback.as_ref().map(Playback::state) {
            Some(State::Finished) => {}
            Some(State::Failed(error)) => {
                self.sound = None;
                self.show_failure("The sound could not be played", error);

                return Task::none();
            }
            _ => return Task::none(),
        }

        let (chat, id, is_voice) = (sound.chat.clone(), sound.id.clone(), sound.is_voice);
        self.sound = None;

        if !is_voice {
            return Task::none();
        }

        match self.store.next_voice(&chat, &id) {
            Ok(Some(next)) => self.play_message(chat, &next, 0.0),
            Ok(None) => Task::none(),
            Err(error) => {
                log::error!("failed to look for the next voice message: {error}");

                Task::none()
            }
        }
    }

    // a deleted message falls silent
    pub(super) fn drop_deleted_sound(&mut self) -> rusqlite::Result<()> {
        let Some(sound) = &mut self.sound else {
            return Ok(());
        };

        sound.chat = self.store.resolve(&sound.chat)?;

        let is_here = match self.store.message(&sound.chat, &sound.id)? {
            Some(message) => matches!(message.kind, Kind::Voice | Kind::Audio),
            None => false,
        };

        if !is_here {
            self.sound = None;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::layers::tests::{FRIEND, app_with_open_chat};
    use super::*;
    use crate::app::RecordingMessage;
    use crate::media::movie::tests::sample;
    use crate::media::playback::wait_until;
    use crate::store::NewMessage;

    fn app_with_voices(ids: &[&str]) -> App {
        let mut app = app_with_open_chat();

        for (place, id) in ids.iter().enumerate() {
            let message = NewMessage {
                chat: FRIEND.into(),
                id: String::from(*id),
                sender: FRIEND.into(),
                sent_at: 10 + place as i64,
                kind: Kind::Voice,
                ..NewMessage::default()
            };

            app.store.add_message(&message).expect("failed to add");
        }

        app.reload();

        app
    }

    fn load(app: &mut App, id: &str) {
        let path = Ok(sample("voice.ogg"));

        send(app, SoundMessage::Loaded(FRIEND.into(), id.into(), path));
    }

    fn send(app: &mut App, message: SoundMessage) {
        let _ = app.update(Message::Sound(message));
    }

    fn playing_id(app: &App) -> Option<&str> {
        app.sound.as_ref().map(|sound| sound.id.as_str())
    }

    fn is_played(app: &App, id: &str) -> bool {
        app.message(id).expect("it is there").is_played
    }

    #[test]
    fn the_next_voice_message_starts_by_itself() {
        let mut app = app_with_voices(&["v1", "v2"]);
        send(&mut app, SoundMessage::Press("v1".into()));
        load(&mut app, "v1");
        assert!(!is_played(&app, "v1"));

        wait_until(|| app.sound.as_ref().is_some_and(|sound| sound.position() > 0.0));
        send(&mut app, SoundMessage::Step);
        assert!(is_played(&app, "v1"));
        assert!(!is_played(&app, "v2"));

        // it goes on without its chat
        app.close_chat();
        let is_over = |app: &App| {
            let playback = app.sound.as_ref().and_then(|sound| sound.playback.as_ref());

            playback.is_some_and(|playback| playback.state() == State::Finished)
        };

        wait_until(|| is_over(&app));
        send(&mut app, SoundMessage::Step);
        assert_eq!(playing_id(&app), Some("v2"));

        load(&mut app, "v2");
        wait_until(|| is_over(&app));
        send(&mut app, SoundMessage::Step);
        assert_eq!(playing_id(&app), None);
    }

    #[test]
    fn only_one_plays_and_a_late_file_changes_nothing() {
        let mut app = app_with_voices(&["v1", "v2"]);
        send(&mut app, SoundMessage::Press("v1".into()));
        send(&mut app, SoundMessage::Press("v2".into()));
        load(&mut app, "v1");

        assert_eq!(playing_id(&app), Some("v2"));
        assert!(!is_played(&app, "v1"));
    }

    #[test]
    fn a_deleted_message_falls_silent() {
        let mut app = app_with_voices(&["v1"]);
        send(&mut app, SoundMessage::Press("v1".into()));
        load(&mut app, "v1");

        app.store.delete_message(FRIEND, "v1", FRIEND, false).expect("failed to delete");
        app.reload();
        assert_eq!(playing_id(&app), None);
    }

    #[test]
    fn a_sound_that_still_loads_can_be_cancelled() {
        let mut app = app_with_voices(&["v1"]);

        for press in [SoundMessage::Press("v1".into()), SoundMessage::PressPlaying] {
            send(&mut app, SoundMessage::Press("v1".into()));
            send(&mut app, press);
            load(&mut app, "v1");
            assert_eq!(playing_id(&app), None);
        }
    }

    #[test]
    fn a_late_sound_is_not_heard_in_a_recording() {
        let mut app = app_with_voices(&["v1"]);
        send(&mut app, SoundMessage::Press("v1".into()));

        let _ = app.update(Message::Recording(RecordingMessage::Start));
        load(&mut app, "v1");
        assert_eq!(playing_id(&app), None);
    }
}
