use iced::widget::image::Handle;
use iced::{Point, Task, Vector};

use super::{NumberMessage, NewCallDialog, App, ChatAction, Filter, ForwardDialog, Message, Search};
use crate::store::Reactor;
use crate::whatsapp::Member;

// lies over the window, one at a time
#[derive(Debug, Clone)]
pub enum Layer {
    Menu { menu: Menu, at: Anchor },
    Dialog(Dialog),
    // of a person or group, none until it is loaded
    Picture(Option<Handle>),
}

// the corner of the window that a menu hangs on
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    pub point: Point,
    // its right edge is there, not its left one
    pub opens_left: bool,
    // its lower edge is there, not its upper one
    pub opens_up: bool,
}

impl From<Point> for Anchor {
    fn from(point: Point) -> Self {
        Self {
            point,
            opens_left: false,
            opens_up: false,
        }
    }
}

// where nothing else is said, the text is the id of a message in the open chat
#[derive(Debug, Clone, PartialEq)]
pub enum Menu {
    // for all chats, above the list
    Chats,
    // the id of a chat in the list
    Chat(String),
    // above the chat with this id
    OpenChat(String),
    MuteTime(String),
    // the id of someone in the open group
    Member(String),
    Message(String),
    // every emoji, for a message
    React(String),
    // and for the field
    Emojis,
    PinTime(String),
    // what to do with one that was not sent
    Failed(String),
    // above the list of calls
    Calls,
    // the id of a call
    Call(String),
    // a phone number in digits
    Number(String),
    // who gave which emoji
    Reactors {
        id: String,
        reactors: Vec<Reactor>,
    },
}

#[derive(Debug, Clone)]
pub enum Dialog {
    // ids of messages in the open chat
    Delete(Vec<String>),
    ReportMessage(String),
    Forward(ForwardDialog),
    // which chat gets it, with what is typed to find the chat
    SendDocument(String),
    NewCall(NewCallDialog),
    // a chat, and what happens to it after a yes
    Chat { id: String, action: ChatAction },
    // how long new messages of a chat stay, none when nobody knows what it is now
    Timer { id: String, current: Option<u32> },
    RemoveMember(Member),
    DeleteChats(Vec<String>),
    DeleteCalls(Vec<String>),
    ClearCalls,
    LogOut,
}

impl App {
    pub(super) fn open_menu(&mut self, menu: Menu, at: Anchor) {
        if matches!(menu, Menu::React(_) | Menu::Emojis) {
            self.load_emoji_picker();
        }

        self.layer = Some(Layer::Menu { menu, at });
    }

    // one thing at a time, the one on top first
    pub(super) fn step_back(&mut self) -> Task<Message> {
        if self.layer.take().is_some() {
            return Task::none();
        }

        if self.is_fullscreen {
            return self.toggle_fullscreen();
        }

        if self.viewer.take().is_some() {
            return Task::none();
        }

        if let Some(back) = self.step_back_in_calls() {
            return back;
        }

        if self.new_voice.take().is_some() || self.close_pictures() {
            return Task::none();
        }

        if self.stop_selecting() || self.stop_answering() || self.step_back_in_info() || self.stop_editing_profile() {
            return Task::none();
        }

        if self.chat_selection.take().is_some() || self.leave_side_page() {
            return Task::none();
        }

        if self.panel.take().is_some() {
            return Task::none();
        }

        if !self.search.text.is_empty() {
            self.search = Search::default();
        } else if self.open_chat.is_some() {
            self.close_chat();
        } else {
            self.filter = Filter::All;
        }

        Task::none()
    }
}

impl Message {
    // only a menu and a pressed number have a place
    pub fn moved_by(self, distance: Vector) -> Self {
        match self {
            Self::OpenMenu(menu, at) => {
                let point = at.point + distance;

                Self::OpenMenu(menu, Anchor { point, ..at })
            }
            Self::Number(NumberMessage::PressedAt(place)) => Self::Number(NumberMessage::PressedAt(place + distance)),
            other => other,
        }
    }
}

pub fn open_menu(menu: Menu) -> impl Fn(Point) -> Message {
    open_menu_to(menu, false)
}

pub fn open_menu_to(menu: Menu, opens_left: bool) -> impl Fn(Point) -> Message {
    move |point| {
        let at = Anchor {
            opens_left,
            ..point.into()
        };

        Message::OpenMenu(menu.clone(), at)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::app::{ChatMessage, SearchMessage};
    use crate::app::{DeletionMessage, MessageAction, Panel, SelectionMessage};
    use crate::store::{NewMessage, Status, Store};
    use iced::keyboard::Modifiers;
    use std::path::Path;
    use std::sync::Arc;

    pub const FRIEND: &str = "1@s.whatsapp.net";

    pub fn app_with_open_chat() -> App {
        let store = Store::open(Path::new(":memory:")).expect("failed to open store");

        for number in 0..5 {
            store
                .add_message(&NewMessage {
                    chat: FRIEND.into(),
                    id: format!("m{number}"),
                    sender: FRIEND.into(),
                    text: String::from("halo"),
                    sent_at: number,
                    status: Status::Sent,
                    ..NewMessage::default()
                })
                .expect("failed to add");
        }

        let mut app = App::new(Arc::new(store)).0;
        let _ = app.update(Message::Chat(ChatMessage::Open(FRIEND.into())));

        app
    }

    fn act(app: &mut App, id: &str, action: MessageAction) {
        let _ = app.update(Message::Act(id.into(), action));
    }

    #[test]
    fn escape_closes_what_lies_on_top_first() {
        let mut app = app_with_open_chat();
        let _ = app.update(Message::Search(SearchMessage::ShowInChat));
        act(&mut app, "m1", MessageAction::Reply);
        act(&mut app, "m1", MessageAction::Select);
        act(&mut app, "m1", MessageAction::Delete);

        let _ = app.update(Message::Escape);
        assert!(app.layer.is_none());
        assert_eq!(app.selected_messages().len(), 1);

        let _ = app.update(Message::Escape);
        assert!(app.selected_messages().is_empty());

        // the answer is still being written
        assert!(app.stop_answering());
        assert!(matches!(app.panel, Some(Panel::Search(_))));

        let _ = app.update(Message::Escape);
        assert!(app.panel.is_none());
        assert!(app.open_chat.is_some());
    }

    #[test]
    fn a_menu_does_not_survive_a_change_of_the_chat() {
        let mut app = app_with_open_chat();
        let _ = app.update(Message::OpenMenu(Menu::Message("m1".into()), Point::ORIGIN.into()));
        assert!(app.layer.is_some());

        let _ = app.update(Message::Chat(ChatMessage::Open("2@s.whatsapp.net".into())));
        assert!(app.layer.is_none());
    }

    #[test]
    fn shift_marks_everything_in_between() {
        let mut app = app_with_open_chat();
        act(&mut app, "m1", MessageAction::Select);
        let last_row = app.message("m3").expect("it is loaded").row;

        let _ = app.update(Message::ModifiersChanged(Modifiers::SHIFT));
        let _ = app.update(Message::Select(SelectionMessage::Toggle(last_row)));
        assert_eq!(app.selected_messages().len(), 3);

        let _ = app.update(Message::ModifiersChanged(Modifiers::empty()));
        let _ = app.update(Message::Select(SelectionMessage::Toggle(last_row)));
        assert_eq!(app.selected_messages().len(), 2);
    }

    #[test]
    fn a_deletion_can_be_taken_back() {
        let mut app = app_with_open_chat();

        let _ = app.update(Message::Delete(DeletionMessage::ForMe(vec!["m1".into()])));
        assert!(app.message("m1").is_none());
        assert!(app.toast.as_ref().is_some_and(|toast| toast.has_undo));

        let _ = app.update(Message::Delete(DeletionMessage::Undo));
        assert!(app.message("m1").is_some());
    }

    #[test]
    fn an_edit_gives_back_what_was_half_written() {
        let mut app = app_with_open_chat();
        let _ = app.start_edit("m1".into(), "halo");
        let text_of = |app: &App| app.draft().expect("the chat is open").content.text();

        assert_eq!(text_of(&app).trim(), "halo");
        assert!(app.stop_answering());
        assert_eq!(text_of(&app).trim(), "");
    }
}
