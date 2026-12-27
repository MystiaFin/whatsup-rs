use iced::Task;
use iced::advanced::widget::operate;
use iced::advanced::widget::operation::focusable::unfocus;
use iced::widget::operation;

use super::{App, CAPTION, COMPOSER, Dialog, EMOJI_SEARCH, FORWARD_SEARCH, LOCK_FIELD, Layer, Menu, Message};

// which field gets what is typed, none while something without a field lies over the chat
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct TypingPlace(Option<&'static str>);

impl App {
    pub(super) fn typing_place(&self) -> TypingPlace {
        if self.lock.is_closed {
            return TypingPlace(Some(LOCK_FIELD));
        }

        TypingPlace(match &self.layer {
            Some(Layer::Dialog(Dialog::Forward(_) | Dialog::SendDocument(_) | Dialog::NewCall(_))) => Some(FORWARD_SEARCH),
            Some(Layer::Menu { menu: Menu::React(_) | Menu::Emojis, .. }) => Some(EMOJI_SEARCH),
            Some(_) => None,
            None if self.viewer.is_some() => None,
            None if self.picture_page().is_some() => Some(CAPTION),
            None => Some(COMPOSER),
        })
    }

    // the only place that moves the focus when something opens over the chat or closes
    pub(super) fn follow_typing_place(&self, earlier: TypingPlace) -> Task<Message> {
        let place = self.typing_place();

        if place == earlier {
            return Task::none();
        }

        match place.0 {
            Some(field) => operation::focus(field),
            None => operate(unfocus()),
        }
    }

    pub(super) fn focus_typing_place(&self) -> Task<Message> {
        match self.typing_place().0 {
            Some(field) => operation::focus(field),
            None => Task::none(),
        }
    }

    pub(super) fn is_chat_covered(&self) -> bool {
        self.typing_place().0 != Some(COMPOSER)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::layers::tests::app_with_open_chat;
    use crate::app::{DraftMessage, MessageAction};
    use iced::Point;
    use iced::widget::text_editor::{Action, Edit};

    // m1 is a message in the open chat
    fn openers() -> Vec<Message> {
        let act = |action| Message::Act(String::from("m1"), action);
        let menu = Menu::Message(String::from("m1"));

        vec![
            Message::OpenMenu(menu, Point::ORIGIN.into()),
            act(MessageAction::Delete),
            act(MessageAction::Forward),
            act(MessageAction::AskReport),
        ]
    }

    #[test]
    fn nothing_reaches_the_message_field_behind_a_layer() {
        let mut app = app_with_open_chat();
        let type_letter = || Message::Draft(DraftMessage::Change(Action::Edit(Edit::Insert('a'))));
        let _ = app.update(type_letter());

        for opener in openers() {
            let _ = app.update(opener);
            assert_ne!(app.typing_place(), TypingPlace(Some(COMPOSER)));

            let _ = app.update(type_letter());
            let _ = app.update(Message::Draft(DraftMessage::Send));
            let _ = app.update(Message::CloseLayer);

            let text = app.draft().expect("the chat is open").content.text();
            assert_eq!(text.trim(), "a");
            assert_eq!(app.typing_place(), TypingPlace(Some(COMPOSER)));
        }

        assert_eq!(app.open_chat.expect("it is open").messages.len(), 5);
    }

    #[test]
    fn the_forward_dialog_starts_in_its_search_field() {
        let mut app = app_with_open_chat();
        let _ = app.update(Message::Act("m1".into(), MessageAction::Forward));

        assert_eq!(app.typing_place(), TypingPlace(Some(FORWARD_SEARCH)));
    }
}
