use super::*;
use crate::app::{LockMessage, SettingsPart};

fn lock(message: LockMessage) -> Message {
    Message::Lock(message)
}

// from no password over a locked window back to no password
pub fn steps() -> Vec<Message> {
    vec![
        lock(LockMessage::Close),
        lock(LockMessage::TypeFirst("long enough".into())),
        lock(LockMessage::TurnedOn(Ok("1$00$00".into()))),
        lock(LockMessage::Close),
        Message::AskLogOut,
        Message::Escape,
        lock(LockMessage::Checked(false)),
        lock(LockMessage::Checked(true)),
        lock(LockMessage::TurnedOff(true)),
        Message::LeaveSidePage,
        Message::LeaveSidePage,
    ]
}

impl Preview {
    pub fn save_lock(&mut self, name: &str) {
        self.send(Message::Settings(SettingsMessage::Open));
        self.save(&format!("{name}-lock-settings"), WIDE);
        self.send(Message::Settings(SettingsMessage::Show(SettingsPart::Lock)));
        self.send(lock(LockMessage::TypeFirst("long enough".into())));
        self.send(lock(LockMessage::TypeSecond("something".into())));
        self.send(lock(LockMessage::TurnOn));
        self.save(&format!("{name}-lock-new"), WIDE);

        self.send(lock(LockMessage::TurnedOn(Ok("1$00$00".into()))));
        self.app.toast = None;
        self.save(&format!("{name}-lock-on"), WIDE);

        self.send(lock(LockMessage::Close));
        self.send(lock(LockMessage::Type("something".into())));
        self.save(&format!("{name}-lock-closed"), WIDE);
        self.send(lock(LockMessage::Checked(false)));
        self.send(Message::AskLogOut);
        self.save(&format!("{name}-lock-forgotten"), WIDE);

        self.send(lock(LockMessage::Checked(true)));
        self.send(lock(LockMessage::TurnedOff(true)));
        self.app.toast = None;
        self.app.side = None;
    }
}
