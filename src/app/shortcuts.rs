use iced::keyboard::{Key, Modifiers, key};

use super::{LockMessage, Message, NewChatMessage, NewGroupMessage, SearchMessage};

// the same keys as in whatsapp web
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    NewChat,
    NewGroup,
    SearchChats,
    SearchInChat,
    Lock,
}

pub const ALL_SHORTCUTS: [Shortcut; 5] = [
    Shortcut::NewChat,
    Shortcut::NewGroup,
    Shortcut::SearchChats,
    Shortcut::SearchInChat,
    Shortcut::Lock,
];

impl Shortcut {
    pub fn read(key: &Key, physical_key: key::Physical, modifiers: Modifiers) -> Option<Self> {
        let letter = key.to_latin(physical_key)?;

        ALL_SHORTCUTS
            .into_iter()
            .find(|shortcut| shortcut.keys() == (modifiers, letter))
    }

    fn keys(self) -> (Modifiers, char) {
        let usual = Modifiers::CTRL | Modifiers::ALT;

        match self {
            Shortcut::NewChat => (usual, 'n'),
            Shortcut::NewGroup => (usual | Modifiers::SHIFT, 'n'),
            Shortcut::SearchChats => (usual, '/'),
            Shortcut::SearchInChat => (usual | Modifiers::SHIFT, 'f'),
            Shortcut::Lock => (usual, 'l'),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Shortcut::NewChat => "New chat",
            Shortcut::NewGroup => "New group",
            Shortcut::SearchChats => "Search chats",
            Shortcut::SearchInChat => "Search in chat",
            Shortcut::Lock => "App lock",
        }
    }

    // as it stands behind the name of a button
    pub fn label(self) -> String {
        let (modifiers, letter) = self.keys();
        let shift = if modifiers.shift() { "Shift+" } else { "" };

        format!("Ctrl+Alt+{shift}{}", letter.to_ascii_uppercase())
    }

    pub fn message(self) -> Message {
        match self {
            Shortcut::NewChat => Message::NewChat(NewChatMessage::Open),
            Shortcut::NewGroup => Message::NewGroup(NewGroupMessage::Open),
            Shortcut::SearchChats => Message::Search(SearchMessage::ShowAll),
            Shortcut::SearchInChat => Message::Search(SearchMessage::ShowInChat),
            Shortcut::Lock => Message::Lock(LockMessage::Close),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_needs_exactly_its_keys() {
        let press = |modifiers| {
            let key = Key::Character("f".into());

            Shortcut::read(&key, key::Physical::Code(key::Code::KeyF), modifiers)
        };
        let all = Modifiers::CTRL | Modifiers::ALT | Modifiers::SHIFT;

        assert_eq!(press(all), Some(Shortcut::SearchInChat));
        assert_eq!(press(Modifiers::CTRL), None);
        assert_eq!(Shortcut::SearchInChat.label(), "Ctrl+Alt+Shift+F");
    }
}
