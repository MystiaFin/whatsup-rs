use std::collections::HashMap;
use std::time::{Duration, Instant};

use iced::Task;

use super::{App, Message};
use crate::view::time;
use crate::whatsapp::{Activity, ActivityChange, Command, Presence};

// nobody says that they stopped when their connection breaks
const FORGOTTEN_AFTER: Duration = Duration::from_secs(25);
const PAUSED_AFTER: Duration = Duration::from_secs(3);
const REPEATED_AFTER: Duration = Duration::from_secs(10);

// who does what right now, and what the others know about me
#[derive(Default)]
pub struct Activities {
    // by chat id, whoever started first stands first
    people: HashMap<String, Vec<ActivePerson>>,
    // whose presence is asked for, only while i am in front of the open chat
    watched: Option<String>,
    // of that person, none when it is hidden from me
    presence: Option<Presence>,
    // none when i do nothing, or nobody was told
    told: Option<ToldActivity>,
    typed_at: Option<Instant>,
    waits_for_pause: bool,
}

struct ActivePerson {
    id: String,
    name: String,
    activity: Activity,
    until: Instant,
}

struct ToldActivity {
    chat: String,
    activity: Activity,
    at: Instant,
}

#[derive(Debug, Clone)]
pub enum ActivityMessage {
    ForgetOld,
    LookForPause,
}

impl App {
    pub(super) fn update_activities(&mut self, message: ActivityMessage) {
        match message {
            ActivityMessage::ForgetOld => self.activities.forget_old(Instant::now()),
            // what follows after every message
            ActivityMessage::LookForPause => self.activities.waits_for_pause = false,
        }
    }

    pub(super) fn notice_activity(&mut self, change: ActivityChange) -> Task<Message> {
        let is_over = change.activity.is_none();
        self.activities.apply(change, Instant::now());

        if is_over {
            return Task::none();
        }

        wait(FORGOTTEN_AFTER, ActivityMessage::ForgetOld)
    }

    pub(super) fn notice_presence(&mut self, person: &str, presence: Option<Presence>) {
        if self.activities.watched.as_deref() == Some(person) {
            self.activities.presence = presence;
        }
    }

    pub(super) fn notice_typing(&mut self) {
        if self.window_is_focused {
            self.activities.typed_at = Some(Instant::now());
        }
    }

    // a message is there, so nobody writes it any more
    pub(super) fn end_activity(&mut self, chat: &str) {
        self.activities.people.remove(chat);
    }

    // in the list, and above the chat
    pub fn activity_words(&self, chat: &str) -> Option<String> {
        let people = self.activities.people.get(chat)?;
        let first = people.first()?;

        let activity = match first.activity {
            Activity::Typing => "typing…",
            Activity::Recording => "recording audio…",
        };

        if !chat.ends_with("@g.us") {
            return Some(String::from(activity));
        }

        Some(match people.len() {
            1 => format!("{} is {activity}", first.name),
            count => format!("{count} people are typing…"),
        })
    }

    // below the name of the open chat, none when nothing is known
    pub fn presence_words(&self) -> Option<String> {
        let chat = self.open_chat.as_ref()?;

        if self.activities.watched.as_ref() != Some(&chat.id) {
            return None;
        }

        Some(match self.activities.presence? {
            Presence::Online => String::from("online"),
            Presence::LastSeen(at) => {
                let day = time::day_label(time::day_of(at), time::today());

                format!("last seen {} at {}", in_sentence(day), time::clock(at))
            }
        })
    }

    // tells whatsapp only what changed since the last time
    pub(super) fn follow_own_activity(&mut self) -> Task<Message> {
        self.watch_open_person();

        let now = Instant::now();
        let typed_at = self.activities.typed_at;
        let is_typing = typed_at.is_some_and(|at| now.duration_since(at) < PAUSED_AFTER);
        let wanted = self.own_activity(is_typing);

        let is_known = match (&self.activities.told, &wanted) {
            (None, None) => true,
            (Some(told), Some((chat, activity))) => {
                let is_fresh = now.duration_since(told.at) < REPEATED_AFTER;

                is_fresh && told.chat == *chat && told.activity == *activity
            }
            _ => false,
        };

        if !is_known {
            self.tell_own_activity(wanted, now);
        }

        if self.activities.waits_for_pause || self.activities.told.is_none() || !is_typing {
            return Task::none();
        }

        self.activities.waits_for_pause = true;
        let left = typed_at.map_or(PAUSED_AFTER, |at| PAUSED_AFTER - now.duration_since(at));

        wait(left, ActivityMessage::LookForPause)
    }

    fn tell_own_activity(&mut self, wanted: Option<(String, Activity)>, now: Instant) {
        let new_chat = wanted.as_ref().map(|(chat, _)| chat);

        if let Some(told) = self.activities.told.take()
            && new_chat != Some(&told.chat)
        {
            self.command(Command::TellActivity(told.chat, None));
        }

        let Some((chat, activity)) = wanted else {
            return;
        };

        self.command(Command::TellActivity(chat.clone(), Some(activity)));
        self.activities.told = Some(ToldActivity {
            chat,
            activity,
            at: now,
        });
    }

    fn own_activity(&self, is_typing: bool) -> Option<(String, Activity)> {
        let chat = self.chat_in_front()?;

        if !self.can_write() || self.is_blocked(&chat) == Some(true) {
            return None;
        }

        let is_recording = self
            .new_voice
            .as_ref()
            .is_some_and(|voice| voice.recording.is_some());

        if is_recording {
            return Some((chat, Activity::Recording));
        }

        let has_text = self
            .draft()
            .is_some_and(|draft| !draft.content.text().trim().is_empty());

        (is_typing && has_text).then_some((chat, Activity::Typing))
    }

    // none while i look somewhere else, and for the chat with myself
    fn chat_in_front(&self) -> Option<String> {
        if !self.window_is_focused || !self.is_online() {
            return None;
        }

        let chat = self.open_chat.as_ref()?;

        (self.own_id.as_ref() != Some(&chat.id)).then(|| chat.id.clone())
    }

    fn watch_open_person(&mut self) {
        let wanted = self.chat_in_front().filter(|chat| !chat.ends_with("@g.us"));

        if wanted == self.activities.watched {
            return;
        }

        self.activities.presence = None;
        let earlier = std::mem::replace(&mut self.activities.watched, wanted.clone());

        if let Some(person) = earlier {
            self.command(Command::WatchPerson(person, false));
        }

        if let Some(person) = wanted {
            self.command(Command::WatchPerson(person, true));
        }
    }
}

impl Activities {
    fn apply(&mut self, change: ActivityChange, now: Instant) {
        let people = self.people.entry(change.chat).or_default();
        let earlier = people.iter().position(|person| person.id == change.person);

        let Some(activity) = change.activity else {
            people.retain(|person| person.id != change.person);
            return;
        };

        let person = ActivePerson {
            id: change.person,
            name: change.name,
            activity,
            until: now + FORGOTTEN_AFTER,
        };

        match earlier {
            Some(place) => people[place] = person,
            None => people.push(person),
        }
    }

    fn forget_old(&mut self, now: Instant) {
        for people in self.people.values_mut() {
            people.retain(|person| person.until > now);
        }

        self.people.retain(|_, people| !people.is_empty());
    }
}

fn wait(time: Duration, message: ActivityMessage) -> Task<Message> {
    let wait = async move { tokio::time::sleep(time).await };

    Task::perform(wait, move |()| Message::Activity(message.clone()))
}

// "today" and "yesterday", but "Monday"
fn in_sentence(day: String) -> String {
    match day.as_str() {
        "Today" | "Yesterday" => day.to_lowercase(),
        _ => day,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::layers::tests::{FRIEND, app_with_open_chat};
    use crate::app::DraftMessage;
    use crate::whatsapp::Update;
    use iced::widget::text_editor::{Action, Edit, Motion};
    use iced::window;
    use tokio::sync::mpsc;

    fn change(person: &str, activity: Option<Activity>) -> ActivityChange {
        ActivityChange {
            chat: String::from("5@g.us"),
            person: String::from(person),
            name: String::from(person),
            activity,
        }
    }

    fn told(inbox: &mut mpsc::Receiver<Command>) -> Vec<String> {
        let mut commands = Vec::new();

        while let Ok(command) = inbox.try_recv() {
            commands.push(format!("{command:?}"));
        }

        commands
    }

    #[test]
    fn others_hear_of_my_typing_only_while_i_type_in_front_of_the_chat() {
        let mut app = app_with_open_chat();
        let (commands, mut inbox) = mpsc::channel(16);
        let _ = app.update(Message::WhatsApp(Update::Ready(commands)));
        let _ = app.update(Message::WhatsApp(Update::Connected));

        let letter = || Message::Draft(DraftMessage::Change(Action::Edit(Edit::Insert('a'))));
        let _ = app.update(letter());
        assert_eq!(told(&mut inbox), ["SetAvailable(false)"]);

        let _ = app.update(Message::Window(window::Event::Focused));
        let _ = app.update(Message::Draft(DraftMessage::Change(Action::Move(Motion::Left))));
        let watch = format!("WatchPerson({FRIEND:?}, true)");
        assert_eq!(told(&mut inbox), ["SetAvailable(true)", &watch]);

        let _ = app.update(letter());
        let _ = app.update(letter());
        assert_eq!(told(&mut inbox), [format!("TellActivity({FRIEND:?}, Some(Typing))")]);

        let _ = app.update(Message::Window(window::Event::Unfocused));
        let stop = format!("TellActivity({FRIEND:?}, None)");
        let unwatch = watch.replace("true", "false");
        assert_eq!(told(&mut inbox), [unwatch, stop, "SetAvailable(false)".into()]);
    }

    #[test]
    fn typing_is_named_in_groups_and_forgotten_after_a_while() {
        let mut app = app_with_open_chat();
        let now = Instant::now();

        app.activities.apply(change("Ana", Some(Activity::Recording)), now);
        assert_eq!(app.activity_words("5@g.us").as_deref(), Some("Ana is recording audio…"));

        app.activities.apply(change("Budi", Some(Activity::Typing)), now + PAUSED_AFTER);
        assert_eq!(app.activity_words("5@g.us").as_deref(), Some("2 people are typing…"));

        app.activities.forget_old(now + FORGOTTEN_AFTER);
        assert_eq!(app.activity_words("5@g.us").as_deref(), Some("Budi is typing…"));

        app.activities.apply(change("Budi", None), now);
        assert!(app.activity_words("5@g.us").is_none());
    }
}
