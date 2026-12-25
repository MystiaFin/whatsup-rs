use iced::Task;
use iced::widget::{operation, text_editor};

use super::{App, COMPOSER, Message};
use crate::whatsapp::{self, MessagePlace, TextToSend};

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
    fn stop(&mut self) {
        let purpose = std::mem::take(&mut self.purpose);

        if let Purpose::Edit { kept_text, .. } = purpose {
            self.content = text_editor::Content::with_text(&kept_text);
        }
    }
}

impl App {
    pub fn draft(&self) -> Option<&Draft> {
        let chat = self.open_chat.as_ref()?;

        self.drafts.get(&chat.id)
    }

    fn draft_mut(&mut self) -> Option<&mut Draft> {
        let chat = self.open_chat.as_ref()?;

        self.drafts.get_mut(&chat.id)
    }

    pub(super) fn change_draft(&mut self, action: text_editor::Action) {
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
            draft.stop();
            draft.purpose = Purpose::Edit {
                id,
                kept_text: draft.content.text(),
            };
            draft.content = text_editor::Content::with_text(text);
            draft
                .content
                .perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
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

    pub(super) fn send_draft(&mut self) -> Task<Message> {
        if !self.is_online() {
            self.show_toast("You are offline, the message was not sent.");

            return Task::none();
        }

        let (Some(chat), Some(client)) = (&self.open_chat, &self.client) else {
            return Task::none();
        };

        let timer_wait = self.timer_wait();
        let client = client.clone();
        let chat = chat.id.clone();

        let Some(draft) = self.drafts.get_mut(&chat) else {
            return Task::none();
        };

        let text = draft.content.text().trim().to_string();

        if text.is_empty() {
            return Task::none();
        }

        let answers = match std::mem::take(&mut draft.purpose) {
            Purpose::Edit { id, kept_text } => {
                draft.content = text_editor::Content::with_text(&kept_text);

                return self.send_edit(id, text);
            }
            Purpose::Answer(answer) => Some(answer.place),
            Purpose::NewMessage => None,
        };

        draft.content = text_editor::Content::new();

        let outgoing = TextToSend {
            chat,
            text,
            answers,
        };
        let send = whatsapp::send_text(client, self.store.clone(), outgoing, timer_wait);

        self.start_send(send)
    }
}
