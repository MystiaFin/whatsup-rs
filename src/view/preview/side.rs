use super::*;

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
    ]
}

impl Preview {
    // the list of chats and what opens from it
    pub fn save_side(&mut self, name: &str) {
        self.save_activity(name);
        self.save_hint(name);
        self.save_list_head(name);
    }

    fn save_list_head(&mut self, name: &str) {
        self.app.own_id = Some("10@s.whatsapp.net".into());

        let at = Anchor {
            point: Point::new(505.0, 50.0),
            opens_left: true,
            opens_up: false,
        };
        self.send(Message::OpenMenu(Menu::Chats, at));

        for (shot, y) in [("menu", 0.0), ("menu-red", 125.0)] {
            self.pointer = Some(Point::new(450.0, y));
            self.save(&format!("{name}-side-{shot}"), WIDE);
        }

        self.pointer = None;
        self.send(Message::SelectChats(ChatSelectionMessage::Start));
        self.send(Message::SelectChats(ChatSelectionMessage::Toggle("10@s.whatsapp.net".into())));
        self.save(&format!("{name}-side-select"), WIDE);
        self.send(Message::Escape);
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
