use super::*;
use crate::app::{CallsMessage, NumberMessage, PersonFor, SettingsMessage};
use crate::store::{CallOutcome, NewCall};

// what opens in the place of the list or changes its rows
pub fn steps() -> Vec<Message> {
    let select = Message::SelectChats;
    let person = || String::from("1@s.whatsapp.net");

    vec![
        Message::OpenMenu(Menu::Chats, Point::ORIGIN.into()),
        select(ChatSelectionMessage::Start),
        select(ChatSelectionMessage::Toggle(person())),
        select(ChatSelectionMessage::AskDelete),
        Message::CloseLayer,
        select(ChatSelectionMessage::Stop),
        Message::NewChat(NewChatMessage::Open),
        Message::NewChat(NewChatMessage::Search("+62 812 0000 0000".into())),
        Message::NewChat(NewChatMessage::Search("nobody".into())),
        Message::NewChat(NewChatMessage::ShowNumber),
        Message::Contact(ContactMessage::New),
        Message::Contact(ContactMessage::Edit(person())),
        Message::NewGroup(NewGroupMessage::Open),
        Message::NewGroup(NewGroupMessage::Toggle(made_up_contact())),
        Message::NewGroup(NewGroupMessage::ShowDetails),
        Message::Calls(CallsMessage::Open),
        Message::Calls(CallsMessage::Choose(PersonFor::Call)),
        Message::CloseLayer,
        Message::ShowAllChats,
    ]
}

impl Preview {
    // the list of chats and what opens from it
    pub fn save_side(&mut self, name: &str) {
        self.save_activity(name);
        self.save_hint(name);
        self.save_list_head(name);
        self.save_new_chat(name);
        self.save_calls(name);
        self.save_words(name);
    }

    fn save_words(&mut self, name: &str) {
        self.open("5@s.whatsapp.net");
        self.save(&format!("{name}-words"), Size::new(1200.0, 1500.0));

        let messages = [
            Message::ReadMore("w7".into()),
            Message::Number(NumberMessage::PressedAt(Point::new(760.0, 300.0))),
            Message::Number(NumberMessage::Open("+12025550143".into())),
        ];
        messages.into_iter().for_each(|message| self.send(message));
        self.save(&format!("{name}-words-menu"), WIDE);
        self.send(Message::CloseLayer);
    }

    fn save_calls(&mut self, name: &str) {
        const FRIEND: &str = "10@s.whatsapp.net";
        let now = chrono::Utc::now().timestamp();

        for (number, chat, from_me, outcome, seconds) in [
            (0, "1@s.whatsapp.net", true, CallOutcome::Answered, Some(200)),
            (1, FRIEND, false, CallOutcome::Missed, None),
            (2, FRIEND, false, CallOutcome::Missed, None),
            (3, FRIEND, true, CallOutcome::Missed, None),
            (4, FRIEND, false, CallOutcome::Declined, None),
            (5, FRIEND, false, CallOutcome::Answered, Some(3700)),
        ] {
            let call = NewCall {
                id: format!("call-{number}"),
                chat: Some(chat.into()),
                from_me: Some(from_me),
                is_video: number == 5,
                started_at: now - number * 60,
                seconds,
                outcome,
                is_elsewhere: number == 5,
            };

            self.store.add_live_call(&call).unwrap();
        }

        self.store.set_favorites(&[String::from("1@s.whatsapp.net")]).unwrap();
        self.open(FRIEND);
        self.send(Message::ShowAllChats);
        self.save(&format!("{name}-calls-chat"), WIDE);
        self.send(Message::Calls(CallsMessage::Open));
        self.save(&format!("{name}-calls-page"), WIDE);
        self.send(Message::Settings(SettingsMessage::Notify(false)));
        self.send(Message::Calls(CallsMessage::OpenCall("call-1".into())));
        // as wide as the picture of the web page it is compared with
        self.save(&format!("{name}-calls-info"), Size::new(1268.0, 800.0));
        self.send(Message::Settings(SettingsMessage::Notify(true)));
        self.send(Message::OpenMenu(Menu::Calls, Point::new(430.0, 50.0).into()));
        self.save(&format!("{name}-calls-menu"), WIDE);
        self.send(Message::Calls(CallsMessage::Select));
        self.send(Message::Calls(CallsMessage::Toggle("call-1".into())));
        self.save(&format!("{name}-calls-select"), WIDE);
        self.send(Message::Calls(CallsMessage::AskClear));
        self.save(&format!("{name}-calls-clear"), WIDE);
        self.send(Message::CloseLayer);
        self.send(Message::Calls(CallsMessage::Choose(PersonFor::Call)));
        self.save(&format!("{name}-calls-new"), WIDE);
        self.send(Message::CloseLayer);
        self.send(Message::ShowAllChats);
    }

    fn save_list_head(&mut self, name: &str) {
        self.app.own_id = Some("10@s.whatsapp.net".into());

        let at = Anchor {
            point: Point::new(505.0, 50.0),
            opens_left: true,
            opens_up: false,
        };
        self.send(Message::OpenMenu(Menu::Chats, at));

        for (shot, y) in [("menu", 0.0), ("menu-red", 178.0)] {
            self.pointer = Some(Point::new(450.0, y));
            self.save(&format!("{name}-side-{shot}"), WIDE);
        }

        self.pointer = None;
        self.send(Message::SelectChats(ChatSelectionMessage::Start));
        self.send(Message::SelectChats(ChatSelectionMessage::Toggle("10@s.whatsapp.net".into())));
        self.save(&format!("{name}-side-select"), WIDE);
        self.send(Message::Escape);
    }

    fn save_new_chat(&mut self, name: &str) {
        for (shot, messages) in [
            ("new-chat", vec![Message::NewChat(NewChatMessage::Open)]),
            ("number", vec![
                Message::NewChat(NewChatMessage::ShowNumber),
                Message::NewChat(NewChatMessage::TypeNumber("+62 812 0000 0000".into())),
            ]),
            ("contact", vec![Message::Contact(ContactMessage::Edit("1@s.whatsapp.net".into()))]),
            ("members", vec![
                Message::NewGroup(NewGroupMessage::Open),
                Message::NewGroup(NewGroupMessage::Toggle(made_up_contact())),
            ]),
            ("group", vec![
                Message::NewGroup(NewGroupMessage::ShowDetails),
                Message::NewGroup(NewGroupMessage::Name("Book club".into())),
            ]),
        ] {
            messages.into_iter().for_each(|message| self.send(message));
            self.save(&format!("{name}-side-{shot}"), WIDE);
        }

        self.send(Message::ShowAllChats);
    }

    fn save_hint(&mut self, name: &str) {
        self.pointer = Some(Point::new(1415.0, 32.0));
        self.save(&format!("{name}-side-hint"), WIDE);
        self.pointer = None;
    }

    fn save_activity(&mut self, name: &str) {
        self.open("10@s.whatsapp.net");

        for (chat, activity) in [
            ("100@g.us", Activity::Typing),
            ("10@s.whatsapp.net", Activity::Recording),
        ] {
            let change = ActivityChange {
                chat: chat.into(),
                person: "1@s.whatsapp.net".into(),
                name: "Budi Example".into(),
                activity: Some(activity),
            };
            self.send(Message::WhatsApp(Update::Activity(change)));
        }

        self.save(&format!("{name}-side-activity"), WIDE);
    }
}

fn made_up_contact() -> Contact {
    Contact {
        id: "3@s.whatsapp.net".into(),
        name: "Citra Sample".into(),
    }
}
