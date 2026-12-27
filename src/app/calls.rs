use std::collections::BTreeSet;

use iced::Task;
use iced::widget::operation;

use super::{App, Dialog, Layer, Message, SidePage};
use crate::store::{Call, Contact, Store};
use crate::view::time::day_of;

pub const CALLS_SEARCH: &str = "calls search";

// everyone i talked to or missed, in the place of the list
#[derive(Default)]
pub struct CallsPage {
    pub search: String,
    pub favorites: Vec<Contact>,
    // the newest first
    pub calls: Vec<Call>,
    // the call whose page is open beside the list
    pub opened: Option<String>,
    // ids of the calls with a mark, none while nothing can be marked
    pub selection: Option<BTreeSet<String>>,
    // comes back with the list of chats
    chat_before: Option<String>,
}

// the same person called again on that day, or i did
pub struct CallGroup<'a> {
    // the newest first, at least one
    pub calls: Vec<&'a Call>,
}

impl CallGroup<'_> {
    pub fn newest(&self) -> &Call {
        self.calls[0]
    }

    pub fn ids(&self) -> Vec<String> {
        self.calls.iter().map(|call| call.id.clone()).collect()
    }

    fn has(&self, id: &str) -> bool {
        self.calls.iter().any(|call| call.id == id)
    }
}

impl CallsPage {
    pub fn groups(&self) -> Vec<CallGroup<'_>> {
        let mut groups: Vec<CallGroup<'_>> = Vec::new();

        for call in &self.calls {
            let is_same = |last: &Call| {
                last.chat == call.chat
                    && last.from_me == call.from_me
                    && last.is_missed() == call.is_missed()
                    && day_of(last.started_at) == day_of(call.started_at)
            };

            match groups.last_mut() {
                Some(group) if is_same(group.newest()) => group.calls.push(call),
                _ => groups.push(CallGroup { calls: vec![call] }),
            }
        }

        groups
    }

    // none when it is gone
    pub fn group_of(&self, id: &str) -> Option<CallGroup<'_>> {
        self.groups().into_iter().find(|group| group.has(id))
    }

    pub fn opened_group(&self) -> Option<CallGroup<'_>> {
        self.group_of(self.opened.as_deref()?)
    }

    pub fn is_selected(&self, group: &CallGroup<'_>) -> bool {
        self.selection.as_ref().is_some_and(|selection| selection.iter().any(|id| group.has(id)))
    }

    pub fn selected_groups(&self) -> Vec<CallGroup<'_>> {
        self.groups().into_iter().filter(|group| self.is_selected(group)).collect()
    }

    fn toggle(&mut self, id: String) {
        let Some(group) = self.group_of(&id) else {
            return;
        };
        let was_selected = self.is_selected(&group);
        let ids = group.ids();

        if let Some(selection) = &mut self.selection {
            selection.retain(|id| !ids.contains(id));

            if !was_selected {
                selection.insert(id);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PersonFor {
    Call,
    Favorite,
}

// who gets called, or becomes a favorite
#[derive(Debug, Clone)]
pub struct NewCallDialog {
    pub person_for: PersonFor,
    pub search: String,
    pub contacts: Vec<Contact>,
}

#[derive(Debug, Clone)]
pub enum CallsMessage {
    Open,
    Search(String),
    OpenCall(String),
    CloseCall,
    Select,
    Toggle(String),
    StopSelecting,
    // both ask first
    AskDelete(Vec<String>),
    AskClear,
    Delete(Vec<String>),
    Clear,
    HideNotificationHint,
    Choose(PersonFor),
    SearchContact(String),
}

impl App {
    pub(super) fn update_calls(&mut self, message: CallsMessage) -> Task<Message> {
        match message {
            CallsMessage::Open => {
                self.open_calls();
            }
            CallsMessage::AskDelete(ids) => self.layer = Some(Layer::Dialog(Dialog::DeleteCalls(ids))),
            CallsMessage::AskClear => self.layer = Some(Layer::Dialog(Dialog::ClearCalls)),
            CallsMessage::Delete(ids) => self.change_calls(|store| store.delete_calls(&ids)),
            CallsMessage::Clear => self.change_calls(Store::clear_calls),
            CallsMessage::HideNotificationHint => self.hides_notification_hint = true,
            CallsMessage::Choose(person_for) => {
                let contacts = self.store.contacts().unwrap_or_else(|error| {
                    log::warn!("failed to read the contacts: {error}");

                    Vec::new()
                });
                let contacts = contacts
                    .into_iter()
                    .filter(|contact| self.can_call(&contact.id))
                    .filter(|contact| person_for == PersonFor::Call || !self.is_favorite(&contact.id))
                    .collect();

                self.layer = Some(Layer::Dialog(Dialog::NewCall(NewCallDialog {
                    person_for,
                    search: String::new(),
                    contacts,
                })));

                return operation::focus(super::FORWARD_SEARCH);
            }
            CallsMessage::SearchContact(text) => {
                if let Some(Layer::Dialog(Dialog::NewCall(dialog))) = &mut self.layer {
                    dialog.search = text;
                }
            }
            CallsMessage::Search(_)
            | CallsMessage::OpenCall(_)
            | CallsMessage::CloseCall
            | CallsMessage::Select
            | CallsMessage::Toggle(_)
            | CallsMessage::StopSelecting => self.change_calls_page(message),
        }

        Task::none()
    }

    fn change_calls_page(&mut self, message: CallsMessage) {
        let Some(SidePage::Calls(page)) = &mut self.side else {
            return;
        };

        match message {
            CallsMessage::Search(text) => page.search = text,
            CallsMessage::OpenCall(id) => page.opened = Some(id),
            CallsMessage::CloseCall => page.opened = None,
            CallsMessage::Select => page.selection = Some(BTreeSet::new()),
            CallsMessage::Toggle(id) => page.toggle(id),
            CallsMessage::StopSelecting => page.selection = None,
            _ => {}
        }

        self.layer = None;
    }

    fn is_favorite(&self, id: &str) -> bool {
        match &self.side {
            Some(SidePage::Calls(page)) => page.favorites.iter().any(|favorite| favorite.id == id),
            _ => false,
        }
    }

    // nothing stays open behind it that could get keys, files or read marks
    fn open_calls(&mut self) {
        self.layer = None;
        self.chat_selection = None;

        if matches!(self.side, Some(SidePage::Calls(_))) {
            return;
        }

        let chat_before = self.open_chat.as_ref().map(|chat| chat.id.clone());

        self.close_chat();
        self.side = Some(SidePage::Calls(CallsPage { chat_before, ..CallsPage::default() }));
        self.reload();
    }

    pub(super) fn leave_calls(&mut self) -> Task<Message> {
        let Some(SidePage::Calls(page)) = &mut self.side else {
            return Task::none();
        };
        let chat_before = page.chat_before.take();

        self.side = None;

        chat_before.map_or_else(Task::none, |chat| self.open(chat))
    }

    // none when the calls are not open
    pub(super) fn step_back_in_calls(&mut self) -> Option<Task<Message>> {
        let Some(SidePage::Calls(page)) = &mut self.side else {
            return None;
        };

        if page.selection.take().is_some() || page.opened.take().is_some() {
            return Some(Task::none());
        }

        Some(self.leave_calls())
    }

    fn change_calls(&mut self, change: impl FnOnce(&Store) -> rusqlite::Result<()>) {
        self.layer = None;

        if let Err(error) = change(&self.store) {
            self.show_failure("Could not delete the calls", error);

            return;
        }

        if let Some(SidePage::Calls(page)) = &mut self.side {
            page.selection = None;
        }

        self.reload();
    }

    // what stands on the open page is not new any more
    pub(super) fn reload_calls(&mut self) -> rusqlite::Result<()> {
        if let Some(SidePage::Calls(page)) = &mut self.side {
            self.store.see_calls()?;
            page.calls = self.store.calls()?;
            page.favorites = self.store.favorites()?;
        }

        self.missed_calls = self.store.new_missed_calls()?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::layers::tests::{FRIEND, app_with_open_chat};
    use crate::store::{CallOutcome, NewCall};

    fn call(chat: &str, from_me: bool, outcome: CallOutcome, started_at: i64) -> Call {
        Call {
            id: started_at.to_string(),
            chat: format!("{chat}@s.whatsapp.net"),
            name: chat.into(),
            from_me: Some(from_me),
            is_video: false,
            started_at,
            outcome,
            seconds: None,
            is_elsewhere: false,
        }
    }

    #[test]
    fn repeated_calls_of_a_day_are_one_line() {
        let calls = vec![
            call("Ana", false, CallOutcome::Missed, 100_000),
            call("Ana", false, CallOutcome::Missed, 99_990),
            call("Ana", false, CallOutcome::Answered, 99_980),
            call("Ana", true, CallOutcome::Answered, 99_970),
            call("Bima", true, CallOutcome::Missed, 99_960),
            call("Bima", true, CallOutcome::Answered, 99_950),
            call("Bima", true, CallOutcome::Answered, 99_950 - 86_400),
        ];
        let mut page = CallsPage { calls, selection: Some(BTreeSet::new()), ..CallsPage::default() };
        let counts: Vec<usize> = page.groups().iter().map(|group| group.calls.len()).collect();

        // whether someone took a call of mine makes no difference
        assert_eq!(counts, [2, 1, 1, 2, 1]);
        assert_eq!(page.group_of("99990").unwrap().newest().started_at, 100_000);

        page.toggle("100000".into());
        assert_eq!(page.selected_groups()[0].ids(), ["100000", "99990"]);
        page.toggle("99990".into());
        assert!(page.selected_groups().is_empty());
    }

    #[test]
    fn the_chat_comes_back_after_the_calls() {
        let mut app = app_with_open_chat();
        let _ = app.update(Message::Calls(CallsMessage::Open));
        assert!(app.open_chat.is_none());

        let _ = app.update(Message::ShowAllChats);
        assert!(app.open_chat.as_ref().is_some_and(|chat| chat.id == FRIEND));

        // one that is opened from a call takes the place of the page
        let _ = app.update(Message::Calls(CallsMessage::Open));
        let _ = app.update(Message::Chat(crate::app::ChatMessage::Open("2@s.whatsapp.net".into())));
        assert!(app.side.is_none());

        // the open call goes first, then the page
        let _ = app.update(Message::Calls(CallsMessage::Open));
        let _ = app.update(Message::Calls(CallsMessage::OpenCall("A".into())));
        let _ = app.update(Message::Escape);
        assert!(matches!(&app.side, Some(SidePage::Calls(page)) if page.opened.is_none()));
        let _ = app.update(Message::Escape);
        assert!(app.side.is_none() && app.open_chat.is_some());
    }

    #[test]
    fn the_open_page_takes_the_mark_away() {
        let mut app = app_with_open_chat();
        let missed = NewCall { id: "A".into(), chat: Some(FRIEND.into()), from_me: Some(false), ..NewCall::default() };

        app.store.add_missed_call(&missed).unwrap();
        app.reload();
        assert_eq!(app.missed_calls, 1);

        let _ = app.update(Message::Calls(CallsMessage::Open));
        assert_eq!(app.missed_calls, 0);
        assert!(matches!(&app.side, Some(SidePage::Calls(page)) if page.calls.len() == 1));
    }
}
