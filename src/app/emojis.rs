use emojis::{Emoji, Group, SkinTone, UnicodeVersion};
use iced::keyboard::{self, Key, key};
use iced::widget::{operation, scrollable};
use iced::{Event, Task};

use super::{App, Layer, Menu, Message, MessageAction};
use crate::store::{RECENT_EMOJIS, SKIN_TONE, Store};

pub const EMOJI_SEARCH: &str = "emoji search";
pub const EMOJI_GRID: &str = "emoji grid";
pub const EMOJIS_PER_ROW: usize = 9;
pub const EMOJI_ROW_HEIGHT: f32 = 36.0;
pub const EMOJI_GRID_HEIGHT: f32 = 252.0;

const MOST_RECENT: usize = 36;
const MOST_FOUND: usize = 72;
// newer ones are missing in the fonts of most computers
const NEWEST: UnicodeVersion = UnicodeVersion::new(16, 0);

pub const SKIN_TONES: [SkinTone; 6] = [
    SkinTone::Default,
    SkinTone::Light,
    SkinTone::MediumLight,
    SkinTone::Medium,
    SkinTone::MediumDark,
    SkinTone::Dark,
];

#[derive(Debug, Clone)]
pub enum EmojiMessage {
    FocusSearch,
    Search(String),
    Show(EmojiPage),
    ChooseTone,
    Tone(SkinTone),
    Mark(Step),
    PickMarked,
    Pick(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EmojiPage {
    Recent,
    Group(Group),
}

#[derive(Debug, Clone, Copy)]
pub enum Step {
    Left,
    Right,
    Up,
    Down,
}

// starts anew each time it opens
pub struct EmojiPicker {
    pub search: String,
    pub page: EmojiPage,
    pub tone: SkinTone,
    pub is_choosing_tone: bool,
    // place of the one that enter picks
    pub marked: usize,
    // last used first
    recent: Vec<&'static str>,
}

impl Default for EmojiPicker {
    fn default() -> Self {
        Self {
            search: String::new(),
            page: EmojiPage::Group(Group::SmileysAndEmotion),
            tone: SkinTone::Default,
            is_choosing_tone: false,
            marked: 0,
            recent: Vec::new(),
        }
    }
}

impl EmojiPicker {
    pub(super) fn load(store: &Store) -> rusqlite::Result<Self> {
        let recent = store.setting(RECENT_EMOJIS)?.unwrap_or_default();
        let tone = store.setting(SKIN_TONE)?.unwrap_or_default();
        let mut picker = Self::default();

        for name in recent.split(' ') {
            picker.recent.extend(emojis::get(name).map(Emoji::as_str));
        }

        if let Some(tone) = tone.parse::<usize>().ok().and_then(|place| SKIN_TONES.get(place)) {
            picker.tone = *tone;
        }

        if !picker.recent.is_empty() {
            picker.page = EmojiPage::Recent;
        }

        Ok(picker)
    }

    // what the grid shows now
    pub fn shown(&self) -> Vec<&'static str> {
        let wanted = self.search.trim().to_lowercase();

        if !wanted.is_empty() {
            return self.find(&wanted);
        }

        match self.page {
            EmojiPage::Recent => self.recent.clone(),
            EmojiPage::Group(group) => group
                .emojis()
                .filter(|emoji| is_known(emoji))
                .map(|emoji| self.toned(emoji))
                .collect(),
        }
    }

    fn find(&self, wanted: &str) -> Vec<&'static str> {
        let mut good = Vec::new();
        let mut others = Vec::new();

        for emoji in emojis::iter() {
            if !is_known(emoji) || !fits(emoji, wanted) {
                continue;
            }

            // "cat" is meant more often than "cat with wry smile"
            let is_exact = emoji.name() == wanted || emoji.shortcodes().any(|code| code == wanted);
            let found = if is_exact { &mut good } else { &mut others };

            found.push(self.toned(emoji));
        }

        good.append(&mut others);
        good.truncate(MOST_FOUND);

        good
    }

    fn toned(&self, emoji: &'static Emoji) -> &'static str {
        emoji.with_skin_tone(self.tone).unwrap_or(emoji).as_str()
    }

    fn mark(&mut self, step: Step) {
        let last = self.shown().len().saturating_sub(1);

        let marked = match step {
            Step::Left => self.marked.saturating_sub(1),
            Step::Right => self.marked + 1,
            Step::Up => self.marked.checked_sub(EMOJIS_PER_ROW).unwrap_or(self.marked),
            Step::Down => self.marked + EMOJIS_PER_ROW,
        };

        self.marked = marked.min(last);
    }

    // the row of the marked one in the middle, the grid stops at its ends by itself
    fn scroll_to_marked(&self) -> Task<Message> {
        let row = (self.marked / EMOJIS_PER_ROW) as f32;
        let above = (EMOJI_GRID_HEIGHT - EMOJI_ROW_HEIGHT) / 2.0;
        let y = f32::max(row * EMOJI_ROW_HEIGHT - above, 0.0);

        operation::scroll_to(EMOJI_GRID, scrollable::AbsoluteOffset { x: 0.0, y })
    }

    fn remember(&mut self, emoji: &'static str) {
        self.recent.retain(|recent| *recent != emoji);
        self.recent.insert(0, emoji);
        self.recent.truncate(MOST_RECENT);
    }
}

fn is_known(emoji: &Emoji) -> bool {
    emoji.unicode_version() <= NEWEST
}

// every word is the start of a word in one of its names
fn fits(emoji: &Emoji, wanted: &str) -> bool {
    let names = || std::iter::once(emoji.name()).chain(emoji.shortcodes());

    for word in wanted.split_whitespace() {
        let starts_with_it = |name: &str| {
            name.split([' ', '_', '-'])
                .any(|part| part.to_lowercase().starts_with(word))
        };

        if !names().any(starts_with_it) {
            return false;
        }
    }

    true
}

// the search has the focus, these keys are for the grid below it
pub fn read_emoji_key(event: &Event) -> Option<Message> {
    let Event::Keyboard(keyboard::Event::KeyPressed { key: Key::Named(key), .. }) = event else {
        return None;
    };

    let message = match key {
        key::Named::ArrowLeft => EmojiMessage::Mark(Step::Left),
        key::Named::ArrowRight => EmojiMessage::Mark(Step::Right),
        key::Named::ArrowUp => EmojiMessage::Mark(Step::Up),
        key::Named::ArrowDown => EmojiMessage::Mark(Step::Down),
        key::Named::Enter => EmojiMessage::PickMarked,
        _ => return None,
    };

    Some(Message::Emoji(message))
}

impl App {
    pub(super) fn update_emojis(&mut self, message: EmojiMessage) -> Task<Message> {
        match message {
            EmojiMessage::FocusSearch => return operation::focus(EMOJI_SEARCH),
            EmojiMessage::Search(text) => {
                self.emoji_picker.search = text;

                return self.show_from_start();
            }
            EmojiMessage::Show(page) => {
                self.emoji_picker.page = page;
                self.emoji_picker.search.clear();

                return self.show_from_start();
            }
            EmojiMessage::ChooseTone => {
                self.emoji_picker.is_choosing_tone = !self.emoji_picker.is_choosing_tone;
            }
            EmojiMessage::Tone(tone) => self.choose_tone(tone),
            EmojiMessage::Mark(step) => {
                self.emoji_picker.mark(step);

                return self.emoji_picker.scroll_to_marked();
            }
            EmojiMessage::PickMarked => {
                let marked = self.emoji_picker.marked;

                if let Some(emoji) = self.emoji_picker.shown().get(marked) {
                    return self.pick_emoji(emoji);
                }
            }
            EmojiMessage::Pick(emoji) => return self.pick_emoji(emoji),
        }

        Task::none()
    }

    pub(super) fn load_emoji_picker(&mut self) {
        match EmojiPicker::load(&self.store) {
            Ok(picker) => self.emoji_picker = picker,
            Err(error) => self.show_failure("Could not read the last emojis", error),
        }
    }

    fn show_from_start(&mut self) -> Task<Message> {
        self.emoji_picker.marked = 0;

        // clicks on a page take the focus from the search
        Task::batch([
            self.emoji_picker.scroll_to_marked(),
            operation::focus(EMOJI_SEARCH),
        ])
    }

    fn choose_tone(&mut self, tone: SkinTone) {
        self.emoji_picker.tone = tone;
        self.emoji_picker.is_choosing_tone = false;

        let place = SKIN_TONES.iter().position(|other| *other == tone).unwrap_or(0);

        if let Err(error) = self.store.set_setting(SKIN_TONE, &place.to_string()) {
            self.show_failure("Could not remember the skin tone", error);
        }
    }

    fn pick_emoji(&mut self, emoji: &'static str) -> Task<Message> {
        let Some(Layer::Menu { menu, .. }) = &self.layer else {
            return Task::none();
        };

        let menu = menu.clone();
        self.emoji_picker.remember(emoji);

        if let Err(error) = self.store.set_setting(RECENT_EMOJIS, &self.emoji_picker.recent.join(" ")) {
            log::error!("failed to save the last emojis: {error}");
        }

        match menu {
            Menu::React(id) => self.act_on_message(id, MessageAction::React(String::from(emoji))),
            Menu::Emojis => {
                // stays open, often more than one is wanted
                self.insert_text(emoji);

                Task::none()
            }
            _ => Task::none(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::DraftMessage;
    use crate::app::layers::tests::app_with_open_chat;
    use iced::Point;
    use iced::widget::text_editor::{Action, Edit, Motion};

    fn send(app: &mut App, message: EmojiMessage) {
        let _ = app.update(Message::Emoji(message));
    }

    #[test]
    fn a_search_finds_names_and_other_names() {
        let mut picker = EmojiPicker::default();
        let mut find = |words: &str| {
            picker.search = String::from(words);

            picker.shown()
        };

        assert_eq!(find("cat")[0], "🐱");
        assert!(find("Thumbs u").contains(&"👍"));
        assert!(find("tada").contains(&"🎉"));
        assert!(find("no such thing").is_empty());
    }

    #[test]
    fn an_emoji_lands_where_the_cursor_is() {
        let mut app = app_with_open_chat();

        for letter in ['a', 'b'] {
            let _ = app.update(Message::Draft(DraftMessage::Change(Action::Edit(Edit::Insert(letter)))));
        }

        let _ = app.update(Message::Draft(DraftMessage::Change(Action::Move(Motion::Left))));
        let _ = app.update(Message::OpenMenu(Menu::Emojis, Point::ORIGIN.into()));
        send(&mut app, EmojiMessage::Search("tada".into()));
        send(&mut app, EmojiMessage::PickMarked);
        assert!(app.layer.is_some());

        let _ = app.update(Message::Escape);
        assert!(app.layer.is_none());
        assert_eq!(app.draft().unwrap().content.text().trim(), "a🎉b");
    }

    #[test]
    fn the_last_ones_and_the_skin_tone_are_remembered() {
        let mut app = app_with_open_chat();
        let open = || Message::OpenMenu(Menu::Emojis, Point::ORIGIN.into());
        let _ = app.update(open());
        send(&mut app, EmojiMessage::Tone(SkinTone::Medium));
        send(&mut app, EmojiMessage::Search("wave".into()));
        assert!(app.emoji_picker.shown().contains(&"👋🏽"));

        for emoji in ["👋🏽", "🎉", "👋🏽"] {
            send(&mut app, EmojiMessage::Pick(emoji));
        }

        let _ = app.update(Message::Escape);
        let _ = app.update(open());
        assert_eq!(app.emoji_picker.shown(), ["👋🏽", "🎉"]);
        assert_eq!(app.emoji_picker.tone, SkinTone::Medium);
    }

    #[test]
    fn the_mark_stays_in_the_grid() {
        let mut picker = EmojiPicker::default();
        let count = picker.shown().len();

        for step in [Step::Up, Step::Left] {
            picker.mark(step);
            assert_eq!(picker.marked, 0);
        }

        for _ in 0..count {
            picker.mark(Step::Down);
        }

        assert_eq!(picker.marked, count - 1);
    }
}
