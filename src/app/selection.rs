use std::collections::BTreeSet;

use iced::{Task, clipboard};

use super::{App, Dialog, Layer, Message, message_menu};
use crate::store;

// messages of the open chat with a mark
#[derive(Debug, Default)]
pub struct Selection {
    pub rows: BTreeSet<i64>,
    // a range starts here
    last_row: Option<i64>,
}

#[derive(Debug, Clone)]
pub enum SelectionMessage {
    Toggle(i64),
    Stop,
    Star,
    Copy,
    Forward,
    Delete,
}

impl App {
    pub(super) fn update_selection(&mut self, message: SelectionMessage) -> Task<Message> {
        match message {
            SelectionMessage::Toggle(row) => self.toggle(row),
            SelectionMessage::Stop => {
                self.stop_selecting();
            }
            SelectionMessage::Star => return self.star_selected(),
            SelectionMessage::Copy => return self.copy_selected(),
            SelectionMessage::Forward => {
                let ids = ids_of(&self.selected_messages());

                self.start_forward(ids);
            }
            SelectionMessage::Delete => {
                let ids = ids_of(&self.selected_messages());

                self.layer = Some(Layer::Dialog(Dialog::Delete(ids)));
            }
        }

        Task::none()
    }

    pub(super) fn start_selecting(&mut self, row: Option<i64>) {
        if let Some(chat) = &mut self.open_chat {
            chat.selection = Some(Selection {
                rows: row.into_iter().collect(),
                last_row: row,
            });
        }
    }

    // returns false when nothing was selected
    pub(super) fn stop_selecting(&mut self) -> bool {
        self.open_chat
            .as_mut()
            .is_some_and(|chat| chat.selection.take().is_some())
    }

    fn toggle(&mut self, row: i64) {
        let takes_range = self.modifiers.shift();

        let Some(chat) = &mut self.open_chat else {
            return;
        };

        let Some(selection) = &mut chat.selection else {
            return;
        };

        let last_row = selection.last_row.replace(row);

        if let Some(last_row) = last_row.filter(|_| takes_range) {
            selection
                .rows
                .extend(rows_between(&chat.messages, last_row, row));

            return;
        }

        let was_selected = selection.rows.remove(&row);

        if !was_selected {
            selection.rows.insert(row);
        }
    }

    // oldest first
    pub fn selected_messages(&self) -> Vec<&store::Message> {
        let Some(chat) = &self.open_chat else {
            return Vec::new();
        };

        let Some(selection) = &chat.selection else {
            return Vec::new();
        };

        chat.messages
            .iter()
            .filter(|message| selection.rows.contains(&message.row))
            .collect()
    }

    fn star_selected(&mut self) -> Task<Message> {
        let selected = self.selected_messages();
        // the star goes only when each of them has one
        let is_starred = !selected.iter().all(|message| message.is_starred);

        let mut changes = Vec::new();

        for id in ids_of(&selected) {
            let Some(change) = self.message_change(&id) else {
                return self.say_offline();
            };

            changes.push(Task::perform(change.star(is_starred), |result| {
                message_menu::report("Could not change the star", result)
            }));
        }

        self.stop_selecting();

        Task::batch(changes)
    }

    fn copy_selected(&mut self) -> Task<Message> {
        let mut lines = Vec::new();

        for message in self.selected_messages() {
            if message_menu::has_words(message) {
                lines.push(message.text.clone());
            }
        }

        self.stop_selecting();
        self.show_toast("Messages copied");

        clipboard::write(lines.join("\n"))
    }
}

fn ids_of(messages: &[&store::Message]) -> Vec<String> {
    messages.iter().map(|message| message.id.clone()).collect()
}

fn rows_between(messages: &[store::Message], one_end: i64, other_end: i64) -> Vec<i64> {
    let place_of = |row| messages.iter().position(|message| message.row == row);

    let (Some(one_place), Some(other_place)) = (place_of(one_end), place_of(other_end)) else {
        return vec![other_end];
    };

    let first = usize::min(one_place, other_place);
    let last = usize::max(one_place, other_place);

    messages[first..=last]
        .iter()
        .map(|message| message.row)
        .collect()
}
