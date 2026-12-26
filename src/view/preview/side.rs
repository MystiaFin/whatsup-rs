use super::*;

impl Preview {
    // the list of chats and what opens from it
    pub fn save_side(&mut self, name: &str) {
        self.save_activity(name);
        self.save_hint(name);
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
