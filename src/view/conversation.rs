use iced::keyboard::{Key, key};
use iced::widget::text_editor::{Binding, Content, KeyPress, Motion, Status as EditorStatus};
use iced::widget::{
    Space, button, column, container, keyed_column, mouse_area, row, scrollable, stack,
    text, text_editor,
};
use iced::{Alignment, Center, Element, Fill, Padding, Point, padding};

use super::avatar::avatar;
use super::click::{on_press_above, on_press_right};
use super::ellipsis::ellipsis;
use super::hint::{hinted, hinted_above, hinted_with, icon_button, round_button};
use super::hover_bar::{Bar, hover_area};
use super::icon::{Icon, icon};
use super::list_item::list_item;
use super::over::over;
use super::wallpaper::wallpaper;
use super::pop_out::pop_out;
use super::quote::{Quoted, quote};
use super::scroll_area::scroll_area;
use super::selection::{self, selectable};
use super::soft_shadow::lifted;
use super::spinner::spinner;
use super::{bubble, message_menu, pinned, recording, sound, start, style, time};
use crate::app::{
    Anchor, App, COMPOSER, CallMessage, ChatAction, ChatMessage, Draft, DraftMessage, InfoMessage, JUMP_TARGET,
    LIST_PADDING, Layer, MESSAGE_LIST, Menu, Message, MessageAction, OlderMessages, OpenChat,
    PicturesMessage, Purpose, RecordingMessage, SearchMessage, bubble_id, can_be_answered,
    Shortcut, open_menu_to,
};
use crate::store::{self, Kind};
use crate::whatsapp::Group;

const HEADER_HEIGHT: f32 = 64.0;
const AVATAR_SIZE: f32 = 40.0;
// the same for all, so nothing moves when one replaces another
const SIGN_HEIGHT: f32 = 40.0;
const NEWEST_SIZE: f32 = 40.0;
const RUN_GAP: f32 = 12.0;
const BUBBLE_GAP: f32 = 2.0 - bubble::SHADOW;

pub fn view(app: &App) -> Element<'_, Message> {
    let Some(chat) = &app.open_chat else {
        return start::view();
    };

    // without the clip its layers are as big as the window, and so is what is painted again
    let mut messages = stack![message_area(app, chat)].clip(true);

    if !chat.sees_newest {
        messages = messages.push(newest_button());
    }

    let background: Element<'_, Message> = match &app.appearance.wallpaper {
        Some(pattern) => wallpaper(pattern).into(),
        None => container(Space::new().width(Fill).height(Fill))
            .style(style::fill(|colors| colors.chat))
            .into(),
    };
    let bottom = if chat.selection.is_some() {
        selection::bar(app)
    } else if app.can_write() {
        composer(app)
    } else {
        left_notice()
    };
    let body = stack![background, column![messages, bottom]];

    column![header(app, chat), sound::bar(app), pinned::bar(chat), body].into()
}

fn header<'a>(app: &'a App, chat: &'a OpenChat) -> Element<'a, Message> {
    let mut names = column![ellipsis(app.shown_name(&chat.id, &chat.name), 16.0, |colors| colors.text)];

    let members = chat.group.as_ref().map(member_names);
    let words = app
        .activity_words(&chat.id)
        .or_else(|| app.presence_words())
        .or(members);

    if let Some(words) = words {
        names = names.push(ellipsis(words, 13.0, |colors| colors.secondary));
    }

    let search = button(icon(Icon::Search, 24.0, |colors| colors.text))
        .padding(8)
        .style(style::round_button)
        .on_press(Message::Search(SearchMessage::ShowInChat));
    let search = hinted_with(search, "Search in chat", Shortcut::SearchInChat);

    let is_open = matches!(
        &app.layer,
        Some(Layer::Menu { menu: Menu::OpenChat(_) | Menu::MuteTime(_), .. })
    );
    let menu = container(icon(Icon::Dots, 24.0, |colors| colors.text))
        .padding(8)
        .style(style::round_box(is_open));
    let menu = over(menu, on_press_right(open_menu_to(Menu::OpenChat(chat.id.clone()), true)));
    let menu = hinted(menu, "Menu");

    let who = row![avatar(app, &chat.id, &chat.name, AVATAR_SIZE), names.spacing(1)]
        .spacing(14)
        .align_y(Center);
    let who = button(container(who).center_y(Fill))
        .width(Fill)
        .height(Fill)
        .padding(0)
        .style(style::bare_button)
        .on_press(Message::Info(InfoMessage::Open(chat.id.clone())));

    let call = app.can_call(&chat.id).then(|| {
        let start = Message::Call(CallMessage::Start(chat.id.clone()));

        icon_button(Icon::Call, "Voice call", start)
    });

    let line = row![who, call, search, menu]
        .spacing(4)
        .align_y(Center);

    container(line)
        .height(HEADER_HEIGHT)
        .padding([0, 16])
        .align_y(Center)
        .into()
}

// me last, as everywhere else
fn member_names(group: &Group) -> String {
    let mut names = Vec::new();
    let mut has_me = false;

    for member in &group.members {
        if member.is_me {
            has_me = true;
        } else {
            names.push(member.name.as_str());
        }
    }

    if has_me {
        names.push("You");
    }

    names.join(", ")
}

// the list with the bar for the bubble under the pointer
fn message_area<'a>(app: &'a App, chat: &'a OpenChat) -> Element<'a, Message> {
    let list = container(message_list(app, chat)).align_bottom(Fill);

    let bar = app.hovered_message().map(|message| {
        // the bar clamps it to the corner that touches the bubble
        let corner = if message.from_me {
            Point::new(f32::MAX, f32::MAX)
        } else {
            Point::new(0.0, f32::MAX)
        };
        let content = message_menu::hover_bar(app, message);

        Bar {
            bubble: bubble_id(&message.id),
            is_right: message.from_me,
            content: pop_out(content, corner, app.appearance.scale, message.id.clone()).into(),
        }
    });

    hover_area(list, bar, app.can_hover(), Message::Hover).into()
}

fn message_row<'a>(
    app: &'a App,
    chat: &'a OpenChat,
    message: &'a store::Message,
    is_first: bool,
    gap: f32,
) -> Element<'a, Message> {
    let bubble = bubble::view(app, chat, message, is_first);
    let selected_rows = chat.selection.as_ref().map(|selection| &selection.rows);
    let is_selected = selected_rows.is_some_and(|rows| rows.contains(&message.row));
    let is_found = app.found.as_ref() == Some(&message.id);

    let bubble = if selected_rows.is_some() {
        selectable(message, is_selected, bubble)
    } else {
        answers_on_double_click(message, bubble, app.can_write())
    };

    let mut row = container(bubble).padding(padding::top(gap));

    if is_selected || is_found {
        row = row.style(style::found);
    }

    if chat.jump_target.as_ref() == Some(&message.id) {
        row = row.id(JUMP_TARGET);
    }

    row.into()
}

fn message_list<'a>(app: &'a App, chat: &'a OpenChat) -> Element<'a, Message> {
    let mut items: Vec<(i64, Element<'a, Message>)> = Vec::new();

    if let Some(sign) = older_sign(app.older_messages(chat)) {
        items.push((i64::MIN, sign));
    }

    let today = time::today();
    let mut previous = None;
    let mut last_day = None;

    for message in &chat.messages {
        let day = time::day_of(message.sent_at);
        let is_new_day = last_day != Some(day);

        if is_new_day {
            // rows count up from 1, so days get the numbers below
            let key = -i64::from(day.to_epoch_days());

            items.push((key, date_chip(time::day_label(day, today))));
            last_day = Some(day);
        }

        let is_first = bubble::starts_run(previous, message);
        let is_sticker = matches!(message.kind, Kind::Sticker | Kind::LottieSticker);
        let gap = if is_first && !is_new_day || is_sticker {
            RUN_GAP
        } else {
            BUBBLE_GAP
        };
        let row = message_row(app, chat, message, is_first, gap);

        items.push((message.row, row));
        previous = Some(message);
    }

    if chat.until.is_some() {
        items.push((i64::MAX, loading_sign()));
    }

    // when the list changes, iced can hand the state of one item to another without
    // looking whether it fits, and panics. a column has none itself and checks what is in it
    let items = items
        .into_iter()
        .map(|(key, item)| (key, list_item(column![item].width(Fill)).into()));

    // the key keeps the state of a message with it when older ones load above
    let list = keyed_column(items)
        .width(Fill)
        .padding(Padding::ZERO.top(LIST_PADDING).bottom(LIST_PADDING));

    let list = scrollable(list)
        .id(MESSAGE_LIST)
        .direction(style::scrollbar_of(2.0))
        .anchor_bottom()
        .width(Fill)
        .style(style::scrollbar);

    scroll_area(list)
        .on_move(|place| {
            app.reacts_to(place)
                .then_some(Message::Chat(ChatMessage::Scrolled(place)))
        })
        .into()
}

// what stands above the first message, none at the start of the chat
fn older_sign(older: OlderMessages) -> Option<Element<'static, Message>> {
    let label = match older {
        OlderMessages::Stored | OlderMessages::OnTheirWay => return Some(loading_sign()),
        OlderMessages::OnPhone => "Get older messages from your phone",
        OlderMessages::PhoneIsSilent => "Open WhatsApp on your phone to see older messages",
        OlderMessages::None => return None,
    };

    let load_older = button(text(label).size(13))
        .style(style::plain_button)
        .on_press(Message::Chat(ChatMessage::LoadOlder));

    Some(container(load_older).center_x(Fill).center_y(SIGN_HEIGHT).into())
}

fn loading_sign() -> Element<'static, Message> {
    container(spinner(20.0, |colors| colors.secondary))
        .center_x(Fill)
        .center_y(SIGN_HEIGHT)
        .into()
}

fn answers_on_double_click<'a>(
    message: &store::Message,
    bubble: Element<'a, Message>,
    can_write: bool,
) -> Element<'a, Message> {
    let mut area = mouse_area(bubble);

    if can_write && can_be_answered(message) {
        area = area.on_double_click(Message::Act(message.id.clone(), MessageAction::Reply));
    }

    area.into()
}

fn newest_button() -> Element<'static, Message> {
    let button = button(icon(Icon::Down, 24.0, |colors| colors.secondary))
        .padding((NEWEST_SIZE - 24.0) / 2.0)
        .style(style::floating_button)
        .on_press(Message::Chat(ChatMessage::ShowNewest));
    let button = hinted_above(button, "Scroll to the newest");

    container(lifted(button, NEWEST_SIZE / 2.0))
        .align_right(Fill)
        .align_bottom(Fill)
        .padding(16)
        .into()
}

fn date_chip(label: String) -> Element<'static, Message> {
    let chip = container(text(label).size(12.5).font(style::MEDIUM))
        .padding([4, 12])
        .style(style::date_chip);

    container(bubble::with_shadow(chip))
        .center_x(Fill)
        .padding([12, 0])
        .into()
}

fn message_input(draft: &Draft) -> Element<'_, Message> {
    text_editor(&draft.content)
        .id(COMPOSER)
        .placeholder("Type a message")
        .on_action(|action| Message::Draft(DraftMessage::Change(action)))
        .key_binding(|press| read_key(press, &draft.content, Message::Draft(DraftMessage::Send)))
        .padding([10, 4])
        .size(15)
        .min_height(20)
        .max_height(160)
        .style(style::composer_input)
        .into()
}

fn composer(app: &App) -> Element<'_, Message> {
    let (Some(chat), Some(draft)) = (&app.open_chat, app.draft()) else {
        return column![].into();
    };

    if app.is_blocked(&chat.id) == Some(true) {
        return blocked_line(&chat.id);
    }

    let has_text = !draft.content.text().trim().is_empty();

    let attach = round_button(Icon::Clip, Message::Pictures(PicturesMessage::Choose));
    let attach = hinted_above(attach, "Attach");

    let smile = container(icon(Icon::Smile, 24.0, |colors| colors.text)).padding(8);
    let smile = over(smile, on_press_above(open_emojis));
    let smile = hinted_above(smile, "Emojis");

    // an edited message stays a text
    let can_speak = !has_text && !matches!(draft.purpose, Purpose::Edit { .. });
    let microphone = round_button(Icon::Microphone, Message::Recording(RecordingMessage::Start));
    let microphone = hinted_above(microphone, "Voice message");

    let mut line = row![attach, smile, message_input(draft)].spacing(4).align_y(Alignment::End);

    if has_text {
        let send = button(icon(Icon::Send, 20.0, |colors| colors.on_accent))
            .padding(8)
            .style(style::accent_button)
            .on_press(Message::Draft(DraftMessage::Send));
        let send = hinted_above(send, "Send");

        line = line.push(container(send).padding([2, 0]));
    }

    if can_speak {
        line = line.push(microphone);
    }

    let line = match &app.new_voice {
        Some(voice) => recording::line(voice),
        None => line.into(),
    };
    let content = column![purpose_box(app, &draft.purpose), line];

    let pill = container(content)
        .padding(Padding::new(6.0).left(8).right(10))
        .style(style::composer);

    container(pill)
        .padding(Padding::new(12.0).top(4))
        .into()
}

// stands where the field would be
fn blocked_line(id: &str) -> Element<'_, Message> {
    let words = text("You blocked this contact.")
        .size(14)
        .style(style::ink(|colors| colors.secondary));
    let unblock = button(text("Unblock").size(14).font(style::MEDIUM))
        .padding([6, 12])
        .style(style::plain_button)
        .on_press(Message::ActOnChat(String::from(id), ChatAction::Unblock));
    let line = row![words, unblock].spacing(4).align_y(Center);

    container(line).center_x(Fill).padding([12, 16]).into()
}

// above the button, so the field can be seen
fn open_emojis(point: Point) -> Message {
    let at = Anchor {
        opens_up: true,
        ..point.into()
    };

    Message::OpenMenu(Menu::Emojis, at)
}

// stands in the place of the field
fn left_notice() -> Element<'static, Message> {
    let words = "You can't send messages to this group because you're no longer a member.";
    let words = text(words)
        .size(14)
        .align_x(Center)
        .style(style::ink(|colors| colors.secondary));

    container(words)
        .center_x(Fill)
        .padding([20, 16])
        .style(style::fill(|colors| colors.surface))
        .into()
}

// what the text is for, above the field
fn purpose_box<'a>(app: &'a App, purpose: &'a Purpose) -> Option<Element<'a, Message>> {
    let content: Element<'_, Message> = match purpose {
        Purpose::NewMessage => return None,
        Purpose::Answer(answer) => {
            let quoted = Quoted {
                chat: &answer.place.chat,
                id: &answer.place.id,
                carrier: None,
                sender_name: &answer.sender_name,
                from_me: answer.from_me,
                words: &answer.text,
                kind: answer.kind,
                seconds: answer.seconds,
            };

            quote(app, quoted)
                .width(Fill)
                .into()
        }
        Purpose::Edit { .. } => row![
            icon(Icon::Edit, 18.0, |colors| colors.accent),
            text("Edit message").size(14).font(style::MEDIUM)
        ]
        .spacing(10)
        .align_y(Center)
        .into(),
    };

    let stop = button(icon(Icon::Close, 20.0, |colors| colors.secondary))
        .padding(8)
        .style(style::round_button)
        .on_press(Message::Draft(DraftMessage::Stop));
    let stop = hinted_above(stop, "Cancel");

    let line = row![container(content).width(Fill), stop]
        .spacing(8)
        .align_y(Center);

    Some(container(line).padding(Padding::new(6.0).bottom(8)).into())
}

// Enter sends, shift+enter starts a new line.
pub fn read_key(press: KeyPress, content: &Content, on_enter: Message) -> Option<Binding<Message>> {
    let is_focused = matches!(press.status, EditorStatus::Focused { .. });
    let is_enter = press.key == Key::Named(key::Named::Enter);

    if is_focused && is_enter && !press.modifiers.shift() {
        return Some(Binding::Custom(on_enter));
    }

    // the field only takes text
    if let Some(Binding::Paste) = Binding::<Message>::from_key_press(press.clone()) {
        return Some(Binding::Sequence(vec![
            Binding::Paste,
            Binding::Custom(Message::Paste),
        ]));
    }

    // not a letter for the message
    if Shortcut::read(&press.key, press.physical_key, press.modifiers).is_some() {
        return None;
    }

    let is_by_word = press.modifiers.jump() && content.selection().is_none();
    let binding = Binding::from_key_press(press)?;

    Some(if is_by_word { widen_to_word(binding) } else { binding })
}

// the field itself only deletes single letters
fn widen_to_word(binding: Binding<Message>) -> Binding<Message> {
    let motion = match binding {
        Binding::Backspace => Motion::WordLeft,
        Binding::Delete => Motion::WordRight,
        other => return other,
    };

    Binding::Sequence(vec![Binding::Select(motion), binding])
}

#[cfg(test)]
mod key_tests {
    use iced::keyboard::Modifiers;
    use iced::keyboard::key::{Code, Physical};

    use super::*;

    fn press_backspace(modifiers: Modifiers, content: &Content) -> Option<Binding<Message>> {
        let press = KeyPress {
            key: Key::Named(key::Named::Backspace),
            modified_key: Key::Named(key::Named::Backspace),
            physical_key: Physical::Code(Code::Backspace),
            modifiers,
            text: None,
            status: EditorStatus::Focused { is_hovered: false },
        };

        read_key(press, content, Message::Paste)
    }

    #[test]
    fn control_and_backspace_delete_a_word() {
        let mut content = Content::with_text("two words");

        let one_letter = press_backspace(Modifiers::empty(), &content);
        assert!(matches!(one_letter, Some(Binding::Backspace)));

        let word = press_backspace(Modifiers::CTRL, &content);
        let Some(Binding::Sequence(steps)) = word else {
            panic!("it is more than a letter");
        };
        assert!(matches!(steps[..], [Binding::Select(Motion::WordLeft), Binding::Backspace]));

        // only what is selected goes
        content.perform(text_editor::Action::SelectAll);
        let selected = press_backspace(Modifiers::CTRL, &content);
        assert!(matches!(selected, Some(Binding::Backspace)));
    }
}
