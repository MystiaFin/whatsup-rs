use iced::{Task, clipboard};

use super::draft::Answer;
use super::{Anchor, App, Dialog, Layer, Menu, Message};
use crate::store::{self, Kind, Status};
use crate::whatsapp::{MessageChange, MessagePlace, PinDuration, ReportedFrom, quote_text};

// the same limit as whatsapp
const EDIT_SECONDS: i64 = 15 * 60;
const MOST_PINNED: usize = 3;

#[derive(Debug, Clone, PartialEq)]
pub enum MessageAction {
    SendAgain,
    Info,
    Reply,
    ReplyPrivately,
    OpenSender,
    // empty takes the reaction back
    React(String),
    ShowReactors(Anchor),
    Copy,
    SaveAs,
    Forward,
    ChoosePinTime,
    Pin(PinDuration),
    Unpin,
    Star,
    Unstar,
    Select,
    AskReport,
    Report,
    Edit,
    Delete,
}

pub fn has_words(message: &store::Message) -> bool {
    let can_have_words = message.kind == Kind::Text || message.kind.has_file();

    can_have_words && !message.text.is_empty() && !message.is_deleted()
}

// whatsapp knows the message and it says something
pub fn can_be_answered(message: &store::Message) -> bool {
    let is_hidden = matches!(message.kind, Kind::Waiting | Kind::ViewOnce | Kind::Call);

    message.status >= Status::Sent && !is_hidden && !message.is_deleted()
}

fn can_be_edited(message: &store::Message, now: i64) -> bool {
    let is_young = now - message.sent_at < EDIT_SECONDS;

    message.from_me && message.kind == Kind::Text && can_be_answered(message) && is_young
}

impl MessageAction {
    // everyone in the chat would see it
    pub fn writes(&self) -> bool {
        use MessageAction::*;

        matches!(self, SendAgain | Reply | React(_) | ChoosePinTime | Pin(_) | Unpin | Edit)
    }
}

// what the menu of a message offers, from top to bottom
pub fn actions_for(message: &store::Message, is_group: bool, now: i64) -> Vec<MessageAction> {
    use MessageAction::*;

    let mut actions = Vec::new();
    let is_known = can_be_answered(message);

    if message.status == Status::Failed {
        actions.push(SendAgain);
    }

    if is_known && message.from_me {
        actions.push(Info);
    }

    if is_known {
        actions.push(Reply);
    }

    if is_known && is_group && !message.from_me {
        actions.extend([ReplyPrivately, OpenSender]);
    }

    if can_be_edited(message, now) {
        actions.push(Edit);
    }

    if has_words(message) {
        actions.push(Copy);
    }

    if message.kind.has_file() && !message.has_no_file() {
        actions.push(SaveAs);
    }

    if is_known {
        actions.extend([
            Forward,
            if message.is_pinned { Unpin } else { ChoosePinTime },
            if message.is_starred { Unstar } else { Star },
        ]);
    }

    actions.push(Select);

    if is_known && !message.from_me {
        actions.push(AskReport);
    }

    actions.push(Delete);

    actions
}

impl App {
    // of the open chat, the viewer can show an older one than those that are loaded
    pub fn message(&self, id: &str) -> Option<&store::Message> {
        let chat = self.open_chat.as_ref()?;
        let viewed = self.viewer.as_ref().map(|viewer| &viewer.message);

        chat.messages.iter().chain(viewed).find(|message| message.id == id)
    }

    pub(super) fn act_on_message(&mut self, id: String, action: MessageAction) -> Task<Message> {
        // it can be gone while its menu is open
        let Some(message) = self.message(&id).cloned() else {
            self.layer = None;

            return Task::none();
        };

        let menu = self.layer.take();

        match action {
            MessageAction::SendAgain => self.send_again(&id),
            MessageAction::Info => {
                self.show_message_info(id);

                Task::none()
            }
            MessageAction::Reply => self.reply(&message),
            MessageAction::ReplyPrivately => self.reply_privately(&message),
            MessageAction::OpenSender => self.open(message.sender),
            MessageAction::React(emoji) => self.react(id, emoji),
            MessageAction::ShowReactors(at) => {
                self.show_reactors(id, at);

                Task::none()
            }
            MessageAction::Copy => {
                self.show_toast("Message copied");

                clipboard::write(message.text)
            }
            MessageAction::SaveAs => self.save_as(&id),
            MessageAction::Forward => {
                self.start_forward(vec![id]);

                Task::none()
            }
            MessageAction::ChoosePinTime => {
                if let Some(Layer::Menu { at, .. }) = menu {
                    self.open_menu(Menu::PinTime(id), at);
                }

                Task::none()
            }
            MessageAction::Pin(duration) => self.pin(id, duration),
            MessageAction::Unpin => self.change_message(
                &id,
                MessageChange::unpin,
                "Could not unpin the message",
            ),
            MessageAction::Star => self.star(&id, true),
            MessageAction::Unstar => self.star(&id, false),
            MessageAction::Select => {
                self.start_selecting(Some(message.row));

                Task::none()
            }
            MessageAction::AskReport => {
                self.layer = Some(Layer::Dialog(Dialog::ReportMessage(id)));

                Task::none()
            }
            MessageAction::Report => self.report(&id, ReportedFrom::Message),
            MessageAction::Edit => {
                let text = self.written_text(&id).unwrap_or(message.text);

                self.start_edit(id, &text)
            }
            MessageAction::Delete => {
                self.layer = Some(Layer::Dialog(Dialog::Delete(vec![id])));

                Task::none()
            }
        }
    }

    fn reply(&mut self, message: &store::Message) -> Task<Message> {
        let Some(chat) = &self.open_chat else {
            return Task::none();
        };

        let answer = answer_to(message, &chat.id);
        self.viewer = None;

        self.start_answer(answer)
    }

    fn reply_privately(&mut self, message: &store::Message) -> Task<Message> {
        let Some(group) = &self.open_chat else {
            return Task::none();
        };

        let answer = answer_to(message, &group.id);
        let opened = self.open(message.sender.clone());

        Task::batch([opened, self.start_answer(answer)])
    }

    fn show_reactors(&mut self, id: String, at: Anchor) {
        let Some(chat) = &self.open_chat else {
            return;
        };

        match self.store.reactors(&chat.id, &id) {
            Ok(reactors) => self.open_menu(Menu::Reactors { id, reactors }, at),
            Err(error) => self.show_failure("Could not read the reactions", error),
        }
    }

    fn react(&mut self, id: String, emoji: String) -> Task<Message> {
        self.change_message(
            &id,
            |change| change.react(emoji),
            "Could not send the reaction",
        )
    }

    fn star(&mut self, id: &str, is_starred: bool) -> Task<Message> {
        self.change_message(
            id,
            move |change| change.star(is_starred),
            "Could not change the star",
        )
    }

    // goes to the pinned message on show, the next one takes its place
    pub(super) fn show_pinned(&mut self) -> Task<Message> {
        let Some(chat) = &mut self.open_chat else {
            return Task::none();
        };

        let Some(place) = chat.shown_pin.checked_rem(chat.pinned.len()) else {
            return Task::none();
        };

        let id = chat.pinned[place].id.clone();
        let chat_id = chat.id.clone();
        chat.shown_pin = place + 1;

        self.open_hit(chat_id, id)
    }

    fn pin(&mut self, id: String, duration: PinDuration) -> Task<Message> {
        let pinned_count = self.open_chat.as_ref().map_or(0, |chat| chat.pinned.len());

        if pinned_count >= MOST_PINNED {
            self.show_toast("Only 3 messages can be pinned. Unpin one of them first.");

            return Task::none();
        }

        self.change_message(
            &id,
            move |change| change.pin(duration),
            "Could not pin the message",
        )
    }

    pub(super) fn report(&mut self, id: &str, place: ReportedFrom) -> Task<Message> {
        let Some(change) = self.message_change(id) else {
            return self.say_offline();
        };

        Task::perform(change.report(place), |result| match result {
            Ok(()) => Message::Toast(String::from("The message was reported")),
            Err(error) => report("Could not report the message", Err(error)),
        })
    }

    // whatsapp has to agree first, so nothing shows before the answer
    fn change_message<Change, Answer, Error>(
        &mut self,
        id: &str,
        start: Change,
        failure: &'static str,
    ) -> Task<Message>
    where
        Change: FnOnce(MessageChange) -> Answer,
        Answer: Future<Output = Result<(), Error>> + Send + 'static,
        Error: std::fmt::Display + Send + 'static,
    {
        let Some(change) = self.message_change(id) else {
            return self.say_offline();
        };

        Task::perform(start(change), move |result| report(failure, result))
    }

    pub(super) fn message_change(&self, id: &str) -> Option<MessageChange> {
        let chat = self.open_chat.as_ref()?;

        self.change_in(&chat.id, id)
    }

    // none while offline
    pub(super) fn change_in(&self, chat: &str, id: &str) -> Option<MessageChange> {
        let client = self.online_client()?;

        Some(MessageChange {
            client: client.clone(),
            store: self.store.clone(),
            chat: String::from(chat),
            id: String::from(id),
        })
    }

    // with the ids of the people in it, whatsapp needs those instead of their names
    pub(super) fn written_text(&self, id: &str) -> Option<String> {
        let chat = self.open_chat.as_ref()?;
        let original = self.store.original(&chat.id, id).ok()??;

        Some(original.text)
    }

    pub(super) fn say_offline(&mut self) -> Task<Message> {
        self.show_toast("You are offline. Try again when you are connected.");

        Task::none()
    }
}

fn answer_to(message: &store::Message, chat: &str) -> Answer {
    // a document without a caption at least has a name
    let name = message.facts.name.as_deref();
    let words = name.filter(|_| message.text.is_empty()).unwrap_or(&message.text);

    Answer {
        place: MessagePlace {
            chat: String::from(chat),
            id: message.id.clone(),
        },
        sender_name: message.sender_name.clone(),
        from_me: message.from_me,
        text: quote_text(words, message.kind),
        kind: message.kind,
        seconds: message.facts.seconds,
    }
}

// plain words for the user, the reason goes into the log
pub fn report(failure: &str, result: Result<(), impl std::fmt::Display>) -> Message {
    Message::Finished(result.map_err(|error| {
        log::warn!("{failure}: {error}");

        String::from(failure)
    }))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn message(from_me: bool, sent_at: i64) -> store::Message {
        store::Message {
            row: 1,
            chat: String::new(),
            id: String::from("A"),
            sender: String::from("1@s.whatsapp.net"),
            sender_name: String::from("Ana"),
            from_me,
            text: String::from("halo"),
            mentions: Vec::new(),
            sent_at,
            status: Status::Sent,
            kind: Kind::Text,
            has_media: false,
            media_path: None,
            is_played: false,
            media_size: None,
            facts: store::FileFacts::default(),
            card: None,
            is_starred: false,
            is_edited: false,
            is_pinned: false,
            forwarded: 0,
            quote: None,
            reactions: Vec::new(),
        }
    }

    #[test]
    fn only_a_young_text_of_mine_can_be_edited() {
        use MessageAction::Edit;

        let mine = message(true, 1000);
        let theirs = message(false, 1000);

        assert!(actions_for(&mine, false, 1010).contains(&Edit));
        assert!(!actions_for(&mine, false, 1000 + EDIT_SECONDS).contains(&Edit));
        assert!(!actions_for(&theirs, false, 1010).contains(&Edit));
    }

    #[test]
    fn a_menu_only_offers_what_can_be_done() {
        use MessageAction::*;

        let failed = store::Message {
            status: Status::Failed,
            ..message(true, 1000)
        };
        assert_eq!(
            actions_for(&failed, false, 1010),
            [SendAgain, Copy, Select, Delete]
        );

        let waiting = store::Message {
            kind: Kind::Waiting,
            ..message(false, 1000)
        };
        assert_eq!(actions_for(&waiting, true, 1010), [Select, Delete]);

        let deleted = store::Message {
            text: String::from(store::DELETED),
            ..message(false, 1000)
        };
        assert_eq!(actions_for(&deleted, true, 1010), [Select, Delete]);

        // it can wait for a long time without a connection
        let unsent = store::Message {
            status: Status::Sending,
            ..message(true, 1000)
        };
        assert_eq!(actions_for(&unsent, false, 1010), [Copy, Select, Delete]);
    }

    #[test]
    fn a_group_adds_what_concerns_only_the_sender() {
        use MessageAction::{OpenSender, ReplyPrivately};

        let theirs = message(false, 1000);

        assert!(actions_for(&theirs, true, 1010).contains(&ReplyPrivately));
        assert!(!actions_for(&theirs, false, 1010).contains(&OpenSender));
        assert!(!actions_for(&message(true, 1000), true, 1010).contains(&OpenSender));
    }
}
