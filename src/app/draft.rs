use std::path::PathBuf;

use iced::Task;
use iced::widget::{operation, text_editor};

use super::{App, COMPOSER, Message, file_window};
use crate::whatsapp::{self, MessagePlace, TextToSend};

#[derive(Debug, Clone)]
pub enum DraftMessage {
    Change(text_editor::Action),
    // no answer and no edit any more
    Stop,
    Send,
    PickImage,
    // for the chat that was open when the window for choosing opened
    ImagePicked { chat: String, path: PathBuf },
    EditFailed { chat: String, id: String, text: String },
}

// what is being written in one chat
#[derive(Default)]
pub struct Draft {
    pub content: text_editor::Content,
    pub purpose: Purpose,
}

#[derive(Default)]
pub enum Purpose {
    #[default]
    NewMessage,
    Answer(Answer),
    Edit {
        id: String,
        // what stood in the field before, it comes back afterwards
        kept_text: String,
    },
}

// the message above the field while an answer is written
pub struct Answer {
    pub place: MessagePlace,
    pub sender_name: String,
    pub from_me: bool,
    pub text: String,
}

impl Draft {
    fn start_edit(&mut self, id: String, text: &str) {
        self.stop();
        self.purpose = Purpose::Edit {
            id,
            kept_text: self.content.text(),
        };
        self.content = text_editor::Content::with_text(text);
        self.content
            .perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
    }

    fn stop(&mut self) {
        let purpose = std::mem::take(&mut self.purpose);

        if let Purpose::Edit { kept_text, .. } = purpose {
            self.content = text_editor::Content::with_text(&kept_text);
        }
    }
}

impl App {
    pub(super) fn update_draft(&mut self, message: DraftMessage) -> Task<Message> {
        let is_typing = matches!(message, DraftMessage::Change(_) | DraftMessage::Send);

        if is_typing && self.is_chat_covered() {
            return Task::none();
        }

        match message {
            DraftMessage::Change(action) => self.change_draft(action),
            DraftMessage::Stop => {
                self.stop_answering();
            }
            DraftMessage::Send => return self.send_draft(),
            DraftMessage::PickImage => {
                if let Some(chat) = &self.open_chat {
                    let chat = chat.id.clone();

                    return file_window::pick_image(move |path| {
                        Message::Draft(DraftMessage::ImagePicked { chat, path })
                    });
                }
            }
            DraftMessage::ImagePicked { chat, path } => return self.write_picture(chat, path),
            DraftMessage::EditFailed { chat, id, text } => self.take_back_edit(chat, id, &text),
        }

        Task::none()
    }

    pub fn draft(&self) -> Option<&Draft> {
        let chat = self.open_chat.as_ref()?;

        self.drafts.get(&chat.id)
    }

    fn draft_mut(&mut self) -> Option<&mut Draft> {
        let chat = self.open_chat.as_ref()?;

        self.drafts.get_mut(&chat.id)
    }

    fn change_draft(&mut self, action: text_editor::Action) {
        if let Some(draft) = self.draft_mut() {
            draft.content.perform(action);
        }
    }

    pub(super) fn start_answer(&mut self, answer: Answer) -> Task<Message> {
        if let Some(draft) = self.draft_mut() {
            draft.stop();
            draft.purpose = Purpose::Answer(answer);
        }

        operation::focus(COMPOSER)
    }

    pub(super) fn start_edit(&mut self, id: String, text: &str) -> Task<Message> {
        if let Some(draft) = self.draft_mut() {
            draft.start_edit(id, text);
        }

        operation::focus(COMPOSER)
    }

    // returns false when there was nothing to stop
    pub(super) fn stop_answering(&mut self) -> bool {
        let Some(draft) = self.draft_mut() else {
            return false;
        };

        if matches!(draft.purpose, Purpose::NewMessage) {
            return false;
        }

        draft.stop();

        true
    }

    fn send_draft(&mut self) -> Task<Message> {
        let Some(draft) = self.draft() else {
            return Task::none();
        };

        let text = draft.content.text().trim().to_string();

        if text.is_empty() {
            return Task::none();
        }

        if let Purpose::Edit { id, .. } = &draft.purpose {
            let id = id.clone();

            return self.send_edit(id, text);
        }

        self.write_text(text)
    }

    fn write_text(&mut self, text: String) -> Task<Message> {
        let Some(chat) = self.open_chat.as_ref().map(|chat| chat.id.clone()) else {
            return Task::none();
        };

        let Some(draft) = self.drafts.get_mut(&chat) else {
            return Task::none();
        };

        let answers = match &draft.purpose {
            Purpose::Answer(answer) => Some(answer.place.clone()),
            _ => None,
        };
        let outgoing = TextToSend {
            chat: chat.clone(),
            text,
            answers,
        };

        // the field keeps the text until it is stored
        if let Err(error) = whatsapp::write_text(&self.store, outgoing) {
            self.show_failure("The message could not be sent", error);

            return Task::none();
        }

        *draft = Draft::default();

        Task::batch([self.show_newest(), self.send_next(chat)])
    }

    // whatsapp has to agree to an edit. when it does not, the text comes back
    fn send_edit(&mut self, id: String, text: String) -> Task<Message> {
        let is_the_same = self
            .message(&id)
            .is_some_and(|message| message.text == text);

        if is_the_same {
            self.stop_answering();

            return Task::none();
        }

        let Some(change) = self.message_change(&id) else {
            return self.say_offline();
        };

        self.stop_answering();

        let chat = change.chat.clone();
        let edit = change.edit(text.clone());

        Task::perform(edit, move |result| match result {
            Ok(()) => Message::Finished(Ok(())),
            Err(error) => {
                log::warn!("failed to edit a message: {error}");

                Message::Draft(DraftMessage::EditFailed {
                    chat: chat.clone(),
                    id: id.clone(),
                    text: text.clone(),
                })
            }
        })
    }

    fn take_back_edit(&mut self, chat: String, id: String, text: &str) {
        self.show_toast("The message could not be changed");

        // the chat can have moved to a new id in the meantime
        let chat = self.store.resolve(&chat).unwrap_or(chat);
        let draft = self.drafts.entry(chat).or_default();

        // another edit has begun, its text stays and this one waits below it
        if let Purpose::Edit { kept_text, .. } = &mut draft.purpose {
            if !kept_text.trim().is_empty() {
                kept_text.push('\n');
            }

            kept_text.push_str(text);

            return;
        }

        draft.start_edit(id, text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::path::Path;
    use std::sync::Arc;

    use crate::store::Store;

    #[test]
    fn a_failed_edit_does_not_replace_another_edit() {
        let store = Store::open(Path::new(":memory:")).expect("failed to open the store");
        let (mut app, _) = App::new(Arc::new(store));
        let chat = String::from("1@s.whatsapp.net");

        app.take_back_edit(chat.clone(), String::from("a"), "first");
        app.take_back_edit(chat.clone(), String::from("b"), "second");

        let draft = app.drafts.get_mut(&chat).expect("the chat has a draft");
        assert_eq!(draft.content.text().trim(), "first");

        draft.stop();
        assert_eq!(draft.content.text().trim(), "second");
    }
}
