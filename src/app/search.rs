use std::time::Duration;

use iced::advanced::widget::operation::scrollable::AbsoluteOffset;
use iced::advanced::widget::operation::{Outcome, Scrollable};
use iced::advanced::widget::{Id, Operation, operate};
use iced::{Rectangle, Task, Vector, task};

use super::{App, ChatMessage, MESSAGE_LIST, Message, Panel};
use crate::store::Hit;
use crate::view;

pub const CHAT_SEARCH: &str = "chat search";
pub const FOUND_MESSAGE: &str = "found message";

const MOST_HITS: u32 = 50;
/// nobody reads the results for half a word
const TYPING_PAUSE: Duration = Duration::from_millis(200);
const TINT_TIME: Duration = Duration::from_secs(2);
/// messages before and after the found one
const SHOWN_AROUND: u32 = 50;

#[derive(Debug, Clone)]
pub enum SearchMessage {
    // in every chat
    All(String),
    ShowInChat,
    InChat(String),
    // the chat, none for all of them, the text and what was found
    Done(Option<String>, String, Result<Vec<Hit>, String>),
    // chat and message id
    OpenHit(String, String),
    HideTint(String),
}

/// A search field and the messages it found.
#[derive(Default)]
pub struct Search {
    pub text: String,
    pub hits: Vec<Hit>,
    /// false until the first answer is here
    pub is_done: bool,
    /// dropping it stops a search that is still waiting
    running: Option<task::Handle>,
}

impl App {
    pub(super) fn update_search(&mut self, message: SearchMessage) -> Task<Message> {
        match message {
            SearchMessage::All(text) => return self.search_all(text),
            SearchMessage::ShowInChat => return self.show_chat_search(),
            SearchMessage::InChat(text) => return self.search_chat(text),
            SearchMessage::Done(chat, text, result) => self.finish_search(chat, text, result),
            SearchMessage::OpenHit(chat, id) => return self.open_hit(chat, id),
            SearchMessage::HideTint(id) => self.hide_tint(&id),
        }

        Task::none()
    }

    fn search_all(&mut self, text: String) -> Task<Message> {
        self.search.text = text;

        self.start_search(None)
    }

    fn search_chat(&mut self, text: String) -> Task<Message> {
        let (Some(chat), Some(Panel::Search(search))) = (&self.open_chat, &mut self.panel) else {
            return Task::none();
        };

        let chat = chat.id.clone();
        search.text = text;

        self.start_search(Some(chat))
    }

    fn start_search(&mut self, chat: Option<String>) -> Task<Message> {
        let store = self.store.clone();

        let Some(search) = self.search_in(chat.as_deref()) else {
            return Task::none();
        };

        let wanted = search.text.trim().to_string();

        if wanted.is_empty() {
            *search = Search {
                text: std::mem::take(&mut search.text),
                ..Search::default()
            };

            return Task::none();
        }

        let find = {
            let (wanted, chat) = (wanted.clone(), chat.clone());

            async move {
                tokio::time::sleep(TYPING_PAUSE).await;

                let read = move || store.search(&wanted, chat.as_deref(), MOST_HITS);

                tokio::task::spawn_blocking(read)
                    .await
                    .map_err(|error| error.to_string())?
                    .map_err(|error| error.to_string())
            }
        };

        let (task, handle) = Task::perform(find, move |result| {
            Message::Search(SearchMessage::Done(chat.clone(), wanted.clone(), result))
        })
        .abortable();

        search.running = Some(handle.abort_on_drop());

        task
    }

    /// The panel when a chat is given, as long as that chat is still open.
    fn search_in(&mut self, chat: Option<&str>) -> Option<&mut Search> {
        let Some(chat) = chat else {
            return Some(&mut self.search);
        };

        let is_open = self.open_chat.as_ref().is_some_and(|open| open.id == chat);

        match &mut self.panel {
            Some(Panel::Search(search)) if is_open => Some(search),
            _ => None,
        }
    }

    fn finish_search(
        &mut self,
        chat: Option<String>,
        wanted: String,
        result: Result<Vec<Hit>, String>,
    ) {
        let Some(search) = self.search_in(chat.as_deref()) else {
            return;
        };

        // the field says something else by now
        if search.text.trim() != wanted {
            return;
        }

        match result {
            Ok(hits) => {
                search.hits = hits;
                search.is_done = true;
            }
            Err(error) => self.show_toast(format!("Could not search: {error}")),
        }
    }

    pub(super) fn open_hit(&mut self, chat: String, id: String) -> Task<Message> {
        let place = self.find_place(&chat, &id);

        let (chat, until) = match place {
            Ok(Some(place)) => place,
            Ok(None) => {
                self.show_toast("This message is no longer here.");

                return Task::none();
            }
            Err(error) => {
                self.show_toast(format!("Could not find the message: {error}"));

                return Task::none();
            }
        };

        self.switch_chat(&chat);

        let Some(open) = &mut self.open_chat else {
            return Task::none();
        };

        let is_loaded = open.messages.iter().any(|message| message.id == id);

        // everything from an old message to today could be thousands
        if !is_loaded {
            open.until = until;
            open.limit = SHOWN_AROUND + 1 + SHOWN_AROUND;
            self.reload();
        }

        if view::panel_covers_chat(self) {
            self.panel = None;
        }

        self.jump_to(id)
    }

    /// The chat of a message, and the last row to show with it.
    fn find_place(&self, chat: &str, id: &str) -> rusqlite::Result<Option<(String, Option<i64>)>> {
        let chat = self.store.resolve(chat)?;

        let Some(row) = self.store.message_row(&chat, id)? else {
            return Ok(None);
        };

        let until = self.store.later_row(&chat, row, SHOWN_AROUND)?;

        Ok(Some((chat, until)))
    }

    /// Moves on from an old message, the same number of messages stays loaded.
    pub(super) fn load_newer(&mut self) -> Task<Message> {
        let Some(open) = &mut self.open_chat else {
            return Task::none();
        };

        let (Some(until), Some(last)) = (open.until, open.messages.last()) else {
            return Task::none();
        };

        let last = last.id.clone();

        match self.store.later_row(&open.id, until, SHOWN_AROUND) {
            Ok(until) => open.until = until,
            Err(error) => {
                self.show_toast(format!("Could not read the chat: {error}"));

                return Task::none();
            }
        }

        self.reload();

        // shows where the reading went on
        self.jump_to(last)
    }

    fn jump_to(&mut self, id: String) -> Task<Message> {
        if let Some(open) = &mut self.open_chat {
            open.is_jumping = true;
            open.sees_newest = false;
        }

        self.found = Some(id.clone());

        let wait = async { tokio::time::sleep(TINT_TIME).await };

        Task::batch([
            operate(ScrollToFound::default()),
            Task::perform(wait, move |()| Message::Search(SearchMessage::HideTint(id.clone()))),
        ])
    }

    pub(super) fn finish_jump(&mut self, from_end: f32) -> Task<Message> {
        if let Some(open) = &mut self.open_chat {
            open.is_jumping = false;
        }

        self.notice_scroll(from_end)
    }

    fn hide_tint(&mut self, id: &str) {
        if self.found.as_deref() == Some(id) {
            self.found = None;
        }
    }
}

/// Puts the found message in the middle of the list and tells where that is.
#[derive(Default)]
pub struct ScrollToFound {
    window: Rectangle,
    content: Rectangle,
    found: Option<Rectangle>,
    /// known after the first round, the second one scrolls there
    from_end: Option<f32>,
}

impl Operation<Message> for ScrollToFound {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Message>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&Id::new(FOUND_MESSAGE)) {
            self.found = Some(bounds);
        }
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        _translation: Vector,
        state: &mut dyn Scrollable,
    ) {
        if id != Some(&Id::new(MESSAGE_LIST)) {
            return;
        }

        self.window = bounds;
        self.content = content_bounds;

        if let Some(from_end) = self.from_end {
            state.scroll_to(AbsoluteOffset {
                x: None,
                y: Some(from_end),
            });
        }
    }

    fn finish(&self) -> Outcome<Message> {
        if let Some(from_end) = self.from_end {
            return Outcome::Some(Message::Chat(ChatMessage::Jumped(from_end)));
        }

        let Some(found) = self.found else {
            // nothing moved, so nobody has seen the newest message
            return Outcome::Some(Message::Chat(ChatMessage::Jumped(f32::INFINITY)));
        };

        Outcome::Chain(Box::new(Self {
            from_end: Some(offset_from_end(self.window, self.content, found)),
            ..Self::default()
        }))
    }
}

/// The list is anchored to the bottom, so it counts from there.
fn offset_from_end(window: Rectangle, content: Rectangle, found: Rectangle) -> f32 {
    let furthest = (content.height - window.height).max(0.0);
    let above = found.center_y() - content.y;
    let from_start = above - window.height / 2.0;

    (furthest - from_start).clamp(0.0, furthest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{NewMessage, Status, Store};
    use std::path::Path;
    use std::sync::Arc;

    const FRIEND: &str = "1@s.whatsapp.net";

    fn app_with_messages(count: i64) -> App {
        let store = Arc::new(Store::open(Path::new(":memory:")).unwrap());

        for number in 0..count {
            store
                .add_message(&NewMessage {
                    chat: FRIEND.into(),
                    id: format!("m{number}"),
                    sender: FRIEND.into(),
                    from_me: false,
                    text: format!("message {number}"),
                    sent_at: number,
                    status: Status::Sent,
                    ..NewMessage::default()
                })
                .unwrap();
        }

        App::new(store).0
    }

    #[test]
    fn found_message_is_centered_from_the_end() {
        let area = |y, height| Rectangle {
            x: 0.0,
            y,
            width: 100.0,
            height,
        };
        let window = area(50.0, 200.0);
        let content = area(50.0, 1000.0);

        assert_eq!(offset_from_end(window, content, area(50.0, 20.0)), 800.0);
        assert_eq!(offset_from_end(window, content, area(540.0, 20.0)), 400.0);
        assert_eq!(offset_from_end(window, content, area(1030.0, 20.0)), 0.0);
        assert_eq!(offset_from_end(window, area(50.0, 90.0), area(60.0, 20.0)), 0.0);
    }

    fn shown(app: &App) -> (&str, &str, usize) {
        let messages = &app.open_chat.as_ref().unwrap().messages;

        (&messages[0].id, &messages[messages.len() - 1].id, messages.len())
    }

    #[test]
    fn old_hit_loads_only_what_is_around_it() {
        let mut app = app_with_messages(1000);

        let _ = app.update(Message::Search(SearchMessage::OpenHit(FRIEND.into(), "m300".into())));
        assert_eq!(shown(&app), ("m250", "m350", 101));
        assert_eq!(app.found.as_deref(), Some("m300"));

        let _ = app.update(Message::Search(SearchMessage::HideTint("m300".into())));
        assert_eq!(app.found, None);

        let _ = app.update(Message::Chat(ChatMessage::LoadNewer));
        assert_eq!(shown(&app), ("m300", "m400", 101));
        assert_eq!(app.found.as_deref(), Some("m350"));

        let _ = app.update(Message::Chat(ChatMessage::ShowNewest));
        assert_eq!(shown(&app), ("m900", "m999", 100));
        assert!(app.open_chat.as_ref().unwrap().until.is_none());
    }

    #[test]
    fn reading_on_ends_at_the_newest_message() {
        let mut app = app_with_messages(200);

        let _ = app.update(Message::Search(SearchMessage::OpenHit(FRIEND.into(), "m90".into())));
        assert_eq!(shown(&app), ("m40", "m140", 101));

        let _ = app.update(Message::Chat(ChatMessage::LoadNewer));
        let _ = app.update(Message::Chat(ChatMessage::LoadNewer));
        assert_eq!(shown(&app), ("m99", "m199", 101));
        assert!(app.open_chat.as_ref().unwrap().until.is_none());
    }

    #[test]
    fn newest_message_counts_as_seen_only_at_the_end() {
        let mut app = app_with_messages(300);
        let sees_newest = |app: &App| app.open_chat.as_ref().unwrap().sees_newest;

        let _ = app.update(Message::Chat(ChatMessage::Open(FRIEND.into())));
        assert!(sees_newest(&app));

        // the list still has its old position until the jump is done
        let _ = app.update(Message::Search(SearchMessage::OpenHit(FRIEND.into(), "m250".into())));
        let _ = app.update(Message::Chat(ChatMessage::Scrolled(0.0)));
        assert!(!sees_newest(&app));

        let _ = app.update(Message::Chat(ChatMessage::Jumped(900.0)));
        assert!(!sees_newest(&app));
        let _ = app.update(Message::Chat(ChatMessage::Scrolled(0.0)));
        assert!(sees_newest(&app));

        // the end of what is loaded is not the end of the chat
        let _ = app.update(Message::Search(SearchMessage::OpenHit(FRIEND.into(), "m20".into())));
        let _ = app.update(Message::Chat(ChatMessage::Jumped(0.0)));
        assert!(!sees_newest(&app));

        let _ = app.update(Message::Chat(ChatMessage::ShowNewest));
        assert!(sees_newest(&app));
    }

    #[test]
    fn late_results_are_dropped() {
        let mut app = app_with_messages(3);
        let hits = app.store.search("message", None, 50).unwrap();

        let _ = app.update(Message::Search(SearchMessage::All("mess".into())));
        let _ = app.update(Message::Search(SearchMessage::Done(None, "me".into(), Ok(hits.clone()))));
        assert!(app.search.hits.is_empty());

        let _ = app.update(Message::Search(SearchMessage::Done(None, "mess".into(), Ok(hits.clone()))));
        assert_eq!(app.search.hits.len(), 3);

        let _ = app.update(Message::Search(SearchMessage::All(String::new())));
        assert!(app.search.hits.is_empty());

        // the panel closed while its search was running
        let _ = app.update(Message::Search(SearchMessage::Done(Some(FRIEND.into()), "mess".into(), Ok(hits))));
        assert!(app.search.hits.is_empty());
    }

    #[test]
    fn escape_goes_back_one_step_at_a_time() {
        let mut app = app_with_messages(3);

        let _ = app.update(Message::Chat(ChatMessage::Open(FRIEND.into())));
        let _ = app.update(Message::Search(SearchMessage::All("mess".into())));
        let _ = app.update(Message::Search(SearchMessage::ShowInChat));
        assert!(app.panel.is_some());

        let _ = app.update(Message::Escape);
        assert!(app.panel.is_none());
        assert_eq!(app.search.text, "mess");

        let _ = app.update(Message::Escape);
        assert_eq!(app.search.text, "");
        assert!(app.open_chat.is_some());

        let _ = app.update(Message::Escape);
        assert!(app.open_chat.is_none());
    }
}
