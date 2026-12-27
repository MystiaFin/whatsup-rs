use std::time::{Duration, Instant};

use iced::{Subscription, Task};

use super::{App, Message};
use crate::media::call_sound::{self, Held};
use crate::store::{CallOutcome, NewCall};
use crate::whatsapp::{self, CallOffer, CallProgress, LiveCall};

const LOOK_EVERY: Duration = Duration::from_millis(250);
// nobody answers after that
const LONGEST_RING: Duration = Duration::from_secs(60);

// the only one there is, a second one stays on the phone
pub struct Call {
    // tells it from earlier ones, whose answers can still arrive
    number: u64,
    from_me: bool,
    // unix seconds
    started_at: i64,
    pub chat: String,
    pub name: String,
    pub stage: CallStage,
    pub is_muted: bool,
    // none before it has started
    live: Option<LiveCall>,
    began_at: Instant,
    // the sound of waiting
    ring: Option<Held>,
}

pub enum CallStage {
    Offered(CallOffer),
    Waiting(CallProgress),
    // since when
    Talking(Instant),
}

#[derive(Debug, Clone)]
pub enum CallMessage {
    // the id of a chat
    Start(String),
    Answer,
    HangUp,
    ToggleMute,
    Started(u64, Result<LiveCall, String>),
    Muted(Result<(), String>),
    Step,
}

impl App {
    // with one person, groups have no calls here
    pub fn can_call(&self, chat: &str) -> bool {
        chat.ends_with("@s.whatsapp.net") && self.own_id.as_deref() != Some(chat)
    }

    pub(super) fn watch_call(&self) -> Subscription<Message> {
        if self.call.is_none() {
            return Subscription::none();
        }

        iced::time::every(LOOK_EVERY).map(|_now| Message::Call(CallMessage::Step))
    }

    pub(super) fn update_call(&mut self, message: CallMessage) -> Task<Message> {
        match message {
            CallMessage::Start(chat) => self.start_call(chat),
            CallMessage::Answer => self.answer_call(),
            CallMessage::HangUp => self.hang_up(),
            CallMessage::ToggleMute => self.toggle_mute(),
            CallMessage::Started(number, result) => self.follow_call(number, result),
            CallMessage::Muted(result) => {
                if let Err(error) = result {
                    log::warn!("failed to tell that the microphone changed: {error}");
                }

                Task::none()
            }
            CallMessage::Step => self.look_at_call(),
        }
    }

    pub(super) fn receive_call(&mut self, offer: CallOffer) -> Task<Message> {
        if self.call.is_some() {
            return Task::none();
        }

        let chat = offer.chat.clone();

        self.pause_sound();
        self.show_call(chat, CallStage::Offered(offer));

        self.raise_window(None)
    }

    // whoever called gave up, or it was answered on the phone
    pub(super) fn withdraw_call(&mut self, id: &str) {
        let is_offered = self.call.as_ref().is_some_and(|call| {
            matches!(&call.stage, CallStage::Offered(offer) if offer.id == id)
        });

        if is_offered {
            self.call = None;
        }
    }

    // how it went, for the chat and the page with the calls
    fn write_down(&mut self, call: &Call, id: String) {
        let (outcome, seconds) = match &call.stage {
            CallStage::Talking(since) => {
                let seconds = u32::try_from(since.elapsed().as_secs()).unwrap_or(u32::MAX);

                (CallOutcome::Answered, Some(seconds))
            }
            CallStage::Offered(_) => (CallOutcome::Declined, None),
            // i answered, but no sound ever came
            CallStage::Waiting(_) if !call.from_me => (CallOutcome::Answered, None),
            CallStage::Waiting(_) => (CallOutcome::Missed, None),
        };
        let written = self.store.add_live_call(&NewCall {
            id,
            chat: Some(call.chat.clone()),
            from_me: Some(call.from_me),
            is_video: false,
            started_at: call.started_at,
            seconds,
            outcome,
            is_elsewhere: false,
        });

        if let Err(error) = written {
            log::warn!("failed to write down a call: {error}");
        }

        self.reload();
    }

    fn start_call(&mut self, chat: String) -> Task<Message> {
        if self.call.is_some() || !self.can_call(&chat) {
            return Task::none();
        }

        if self.new_voice.is_some() {
            self.show_toast("Finish your voice message first");

            return Task::none();
        }

        let Some(client) = self.online_client() else {
            self.show_toast("You are offline. Try again when you are connected.");

            return Task::none();
        };

        self.layer = None;
        self.pause_sound();
        let number = self.show_call(chat.clone(), CallStage::Waiting(CallProgress::Calling));

        Task::perform(whatsapp::start_call(client, chat), move |result| {
            Message::Call(CallMessage::Started(number, result))
        })
    }

    fn answer_call(&mut self) -> Task<Message> {
        let Some(client) = self.online_client() else {
            return Task::none();
        };
        let Some(call) = &mut self.call else {
            return Task::none();
        };
        let CallStage::Offered(offer) = &call.stage else {
            return Task::none();
        };

        let offer = offer.clone();
        let number = call.number;

        call.stage = CallStage::Waiting(CallProgress::Connecting);
        call.ring = None;

        // the microphone belongs to the call now
        self.new_voice = None;

        Task::perform(whatsapp::answer_call(client, offer), move |result| {
            Message::Call(CallMessage::Started(number, result))
        })
    }

    fn hang_up(&mut self) -> Task<Message> {
        let Some(call) = self.call.take() else {
            return Task::none();
        };

        if let Some(live) = call.live.clone() {
            self.write_down(&call, live.id());

            return Task::future(live.hang_up()).discard();
        }

        if let CallStage::Offered(offer) = &call.stage {
            self.write_down(&call, offer.id.clone());
        }

        match (call.stage, self.online_client()) {
            (CallStage::Offered(offer), Some(client)) => {
                Task::future(whatsapp::decline_call(client, offer)).discard()
            }
            // it ends as soon as it has started
            _ => Task::none(),
        }
    }

    fn toggle_mute(&mut self) -> Task<Message> {
        let Some(call) = &mut self.call else {
            return Task::none();
        };
        let Some(live) = call.live.clone() else {
            return Task::none();
        };

        call.is_muted = !call.is_muted;

        Task::perform(live.set_muted(call.is_muted), |result| {
            Message::Call(CallMessage::Muted(result))
        })
    }

    fn follow_call(&mut self, number: u64, result: Result<LiveCall, String>) -> Task<Message> {
        let current = self.call.as_mut().filter(|call| call.number == number);

        match (current, result) {
            (Some(call), Ok(live)) => {
                call.live = Some(live);

                Task::none()
            }
            (Some(_), Err(error)) => {
                self.call = None;
                self.show_failure("The call could not be started", error);

                Task::none()
            }
            // i hung up before it had started
            (None, Ok(live)) => Task::future(live.hang_up()).discard(),
            (None, Err(_)) => Task::none(),
        }
    }

    fn look_at_call(&mut self) -> Task<Message> {
        let Some(call) = &mut self.call else {
            return Task::none();
        };

        let is_talking = matches!(call.stage, CallStage::Talking(_));

        if !is_talking && call.began_at.elapsed() > LONGEST_RING {
            // someone else's call only stops ringing here, the phone goes on
            if matches!(call.stage, CallStage::Offered(_)) {
                self.call = None;

                return Task::none();
            }

            self.show_toast("No answer");

            return self.hang_up();
        }

        let Some(live) = &call.live else {
            return Task::none();
        };

        match live.progress() {
            CallProgress::Over => {
                let id = live.id();

                if let Some(call) = self.call.take() {
                    self.write_down(&call, id);
                }

                self.show_toast("Call ended");
            }
            CallProgress::Talking if !is_talking => {
                call.stage = CallStage::Talking(Instant::now());
                call.ring = None;
            }
            CallProgress::Talking => {}
            // a short loss of the connection does not start it again
            _ if is_talking => {}
            progress => call.stage = CallStage::Waiting(progress),
        }

        Task::none()
    }

    fn show_call(&mut self, chat: String, stage: CallStage) -> u64 {
        self.call_count += 1;

        self.call = Some(Call {
            number: self.call_count,
            from_me: matches!(stage, CallStage::Waiting(_)),
            started_at: chrono::Utc::now().timestamp(),
            name: self.store.display_name(&chat).unwrap_or_else(|_| chat.clone()),
            chat,
            stage,
            is_muted: false,
            live: None,
            began_at: Instant::now(),
            ring: call_sound::ring(),
        });

        self.call_count
    }
}

#[cfg(test)]
pub mod tests {
    use super::super::layers::tests::{FRIEND, app_with_open_chat};
    use super::*;

    fn send(app: &mut App, message: CallMessage) {
        let _ = app.update(Message::Call(message));
    }

    pub fn show_waiting_call(app: &mut App, chat: &str) {
        app.show_call(chat.into(), CallStage::Waiting(CallProgress::Ringing));
    }

    #[test]
    fn only_another_person_can_be_called() {
        let mut app = app_with_open_chat();
        app.own_id = Some("9@s.whatsapp.net".into());

        assert!(app.can_call(FRIEND));
        assert!(!app.can_call("9@s.whatsapp.net"));
        assert!(!app.can_call("1@g.us"));
    }

    #[test]
    fn no_call_starts_while_offline() {
        let mut app = app_with_open_chat();
        send(&mut app, CallMessage::Start(FRIEND.into()));

        assert!(app.call.is_none());
        assert!(app.toast.is_some());
    }

    #[test]
    fn a_failure_of_an_earlier_call_does_not_end_this_one() {
        let mut app = app_with_open_chat();
        show_waiting_call(&mut app, FRIEND);
        send(&mut app, CallMessage::HangUp);
        assert!(app.call.is_none());

        show_waiting_call(&mut app, FRIEND);
        send(&mut app, CallMessage::Started(1, Err("late".into())));
        assert!(app.call.is_some());

        send(&mut app, CallMessage::Started(2, Err("now".into())));
        assert!(app.call.is_none());
    }

    #[test]
    fn a_call_nobody_answers_ends() {
        let mut app = app_with_open_chat();
        show_waiting_call(&mut app, FRIEND);
        send(&mut app, CallMessage::Step);

        let call = app.call.as_mut().expect("it still rings");
        call.began_at -= LONGEST_RING;
        send(&mut app, CallMessage::Step);
        assert!(app.call.is_none());
    }

    #[test]
    fn a_call_is_written_down_with_its_length() {
        let mut app = app_with_open_chat();
        show_waiting_call(&mut app, FRIEND);

        let mut call = app.call.take().expect("it rings");
        app.write_down(&call, "A".into());
        call.stage = CallStage::Talking(Instant::now() - Duration::from_secs(70));
        app.write_down(&call, "A".into());

        let line = app.message("A").expect("it is in the chat");
        assert_eq!((line.from_me, line.facts.seconds), (true, Some(70)));
        assert_eq!(app.store.calls().unwrap().len(), 1);
    }
}
