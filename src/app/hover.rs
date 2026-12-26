use iced::advanced::widget::Id;

use super::App;
use crate::store;

// finds the bubble of a message again
pub fn bubble_id(message: &str) -> Id {
    Id::from(format!("bubble {message}"))
}

impl App {
    pub(super) fn hover(&mut self, bubble: Option<Id>) {
        let Some(chat) = &mut self.open_chat else {
            return;
        };

        let is_hovered = |message: &&store::Message| Some(bubble_id(&message.id)) == bubble;
        let hovered = chat.messages.iter().find(is_hovered);

        chat.hovered = hovered.map(|message| message.id.clone());
    }

    // nothing is offered while something else is going on
    pub fn can_hover(&self) -> bool {
        let is_selecting = self.open_chat.as_ref().is_some_and(|chat| chat.selection.is_some());

        self.layer.is_none() && self.viewer.is_none() && !is_selecting
    }

    // the message with the bar above it
    pub fn hovered_message(&self) -> Option<&store::Message> {
        if !self.can_hover() {
            return None;
        }

        self.message(self.open_chat.as_ref()?.hovered.as_deref()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::layers::tests::app_with_open_chat;
    use crate::app::{Message, MessageAction};

    #[test]
    fn nothing_is_hovered_behind_a_layer_or_while_selecting() {
        let hover = || Message::Hover(Some(bubble_id("m1")));

        for action in [MessageAction::Delete, MessageAction::Select] {
            let mut app = app_with_open_chat();
            let _ = app.update(hover());
            assert_eq!(app.hovered_message().map(|message| message.id.as_str()), Some("m1"));

            let _ = app.update(Message::Act("m1".into(), action));
            assert!(app.hovered_message().is_none());

            // it does not come back by itself
            let _ = app.update(Message::Escape);
            assert!(app.hovered_message().is_none());
        }
    }
}
