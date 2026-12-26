use iced::keyboard::{Key, Modifiers, key};

use super::{Message, SEARCH, SearchMessage};

// the same keys as in whatsapp web
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    SearchChats,
    SearchInChat,
}

const ALL: [Shortcut; 2] = [Shortcut::SearchChats, Shortcut::SearchInChat];

impl Shortcut {
    pub fn read(key: &Key, physical_key: key::Physical, modifiers: Modifiers) -> Option<Self> {
        let letter = key.to_latin(physical_key)?;

        ALL.into_iter()
            .find(|shortcut| shortcut.keys() == (modifiers, letter))
    }

    fn keys(self) -> (Modifiers, char) {
        let usual = Modifiers::CTRL | Modifiers::ALT;

        match self {
            Shortcut::SearchChats => (usual, '/'),
            Shortcut::SearchInChat => (usual | Modifiers::SHIFT, 'f'),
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
            Shortcut::SearchChats => Message::Focus(SEARCH),
            Shortcut::SearchInChat => Message::Search(SearchMessage::ShowInChat),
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
