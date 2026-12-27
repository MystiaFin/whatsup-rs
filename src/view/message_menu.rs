use iced::widget::{Column, Row, Space, button, column, container, row, text};
use iced::{Center, Element, Fill, Point, Vector, padding};

use super::avatar::avatar;
use super::click::on_press_right;
use super::ellipsis::ellipsis;
use super::emoji::EMOJI;
use super::hint::hinted;
use super::icon::{Icon, icon};
use super::over::over;
use super::popup::{self, Entry};
use super::style;
use crate::phone::format_phone;
use crate::app::{NewChatMessage, NumberMessage, Anchor, App, Menu, Message, MessageAction, actions_for, can_be_answered, open_menu_to};
use crate::store::{self, ME, Reactor};
use crate::whatsapp::PinDuration;

const USUAL_EMOJIS: [&str; 6] = ["👍", "❤️", "😂", "😮", "😢", "🙏"];
const EMOJI_SIZE: f32 = 19.5;
// an emoji with the room around it
const CELL: f32 = 34.0;
const PILL_HEIGHT: f32 = 41.0;
const PILL_EDGE: f32 = 3.0;
const PILL_WIDTH: f32 = (USUAL_EMOJIS.len() + 1) as f32 * CELL + 2.0 * PILL_EDGE;
const PILL_GAP: f32 = 5.0;
const DIVIDER_ROOM: f32 = 10.0;
const DIVIDER_HEIGHT: f32 = 21.0;
const REACTOR_AVATAR: f32 = 32.0;

// two boxes and how much of them comes before the pointer. the corner of the menu lies on it,
// the emojis are centered above. each of them stops at the edge of the window
pub fn view<'a>(app: &App, message: &store::Message, at: Anchor) -> (Element<'a, Message>, Vector) {
    let is_group = app.open_chat.as_ref().is_some_and(|chat| chat.is_group);
    let can_write = app.can_write();
    let now = chrono::Utc::now().timestamp();
    let mut entries = Vec::new();
    let mut last_entries = Vec::new();

    for action in actions_for(message, is_group, now) {
        if action.writes() && !can_write {
            continue;
        }

        let is_last = matches!(action, MessageAction::AskReport | MessageAction::Delete);
        let group = if is_last { &mut last_entries } else { &mut entries };

        group.push(entry(message, action));
    }

    let groups = vec![entries, last_entries];
    let menu_width = popup::menu_width(&groups);
    let menu = popup::menu(groups);

    if !shows_reactions(app, message) {
        return (menu, Vector::ZERO);
    }

    let wanted = if at.opens_left {
        at.point.x - menu_width
    } else {
        at.point.x
    };
    let menu_left = popup::keep_inside(wanted, menu_width, app.window_width);

    let centered = menu_left + (menu_width - PILL_WIDTH) / 2.0;
    let pill_left = popup::keep_inside(centered, PILL_WIDTH, app.window_width);

    let left = f32::min(menu_left, pill_left);
    let lead = Vector::new(at.point.x - left, PILL_HEIGHT + PILL_GAP);

    let pill = container(reaction_pill(message)).padding(padding::left(pill_left - left));
    let menu = container(menu).padding(padding::left(menu_left - left));
    let boxes = column![pill, menu].spacing(PILL_GAP);

    (boxes.into(), lead)
}

fn shows_reactions(app: &App, message: &store::Message) -> bool {
    can_be_answered(message) && app.can_write()
}

fn reaction_pill<'a>(message: &store::Message) -> Element<'a, Message> {
    let more = over(cell(Icon::Add), on_press_right(open_picker(message)));
    let more = hinted(more, "More emojis");

    pill(emoji_row(message).push(more))
}

fn open_picker(message: &store::Message) -> impl Fn(Point) -> Message + use<> {
    open_menu_to(Menu::React(message.id.clone()), message.from_me)
}

// above the bubble under the pointer
pub fn hover_bar<'a>(app: &App, message: &store::Message) -> Element<'a, Message> {
    let menu = Menu::Message(message.id.clone());
    let dots = over(cell(Icon::Dots), on_press_right(open_menu_to(menu, message.from_me)));
    let dots = hinted(dots, "Menu");

    if !shows_reactions(app, message) {
        return pill(row![dots]);
    }

    let line = container(Space::new().width(1).height(DIVIDER_HEIGHT))
        .style(style::fill(|colors| colors.list_line));

    let react = over(cell(Icon::SmileAdd), on_press_right(open_picker(message)));
    let react = hinted(react, "More emojis");

    let reply = button(cell(Icon::Reply))
        .padding(0)
        .style(style::round_button)
        .on_press(act(message, MessageAction::Reply));
    let reply = hinted(reply, "Reply");

    let bar = emoji_row(message)
        .push(react)
        .push(container(line).center_x(DIVIDER_ROOM))
        .push(reply)
        .push(dots);

    pill(bar)
}

fn cell<'a>(shape: Icon) -> Element<'a, Message> {
    container(icon(shape, 20.0, |colors| colors.text)).center(CELL).into()
}

fn pill<'a>(line: Row<'a, Message>) -> Element<'a, Message> {
    let line = container(line)
        .padding([0.0, PILL_EDGE])
        .center_y(PILL_HEIGHT);

    popup::frame(line, PILL_HEIGHT / 2.0)
}

fn emoji_row<'a>(message: &store::Message) -> Row<'a, Message> {
    let mut line = row![].align_y(Center);

    for emoji in USUAL_EMOJIS {
        let is_mine = message
            .reactions
            .iter()
            .any(|reaction| reaction.is_mine && reaction.emoji == emoji);

        // a second press takes it back
        let reaction = if is_mine { "" } else { emoji };
        let action = MessageAction::React(String::from(reaction));
        let emoji = text(emoji).font(EMOJI).size(EMOJI_SIZE);

        let emoji = button(container(emoji).center(CELL))
            .padding(0)
            .style(style::emoji_button(is_mine))
            .on_press(act(message, action));

        line = line.push(emoji);
    }

    line
}

// for a phone number in a message
pub fn number<'a>(digits: &str) -> Element<'a, Message> {
    let shown = format_phone(digits);
    let chat = Message::NewChat(NewChatMessage::ChatWith(shown.clone()));
    let copy = Message::Number(NumberMessage::Copy(String::from(digits)));
    let add = Message::Number(NumberMessage::Add(String::from(digits)));

    popup::menu(vec![vec![
        Entry::new(Icon::Bubble, format!("Chat with {shown}"), chat),
        Entry::new(Icon::Copy, "Copy phone number", copy),
        Entry::new(Icon::AddPersonLine, "Add to contacts", add),
    ]])
}

pub fn unsent<'a>(message: &store::Message) -> Element<'a, Message> {
    let choices = [MessageAction::SendAgain, MessageAction::Delete];
    let entries = choices.map(|action| entry(message, action));

    popup::menu(vec![entries.into()])
}

pub fn pin_times<'a>(id: &str) -> Element<'a, Message> {
    let times = [
        ("24 hours", PinDuration::Hours24),
        ("7 days", PinDuration::Days7),
        ("30 days", PinDuration::Days30),
    ];

    let entry = |(label, duration)| {
        let action = MessageAction::Pin(duration);

        Entry::new(
            Icon::Pin,
            format!("Pin for {label}"),
            Message::Act(String::from(id), action),
        )
    };

    popup::menu(vec![times.into_iter().map(entry).collect()])
}

pub fn reactors<'a>(app: &App, id: &str, reactors: &[Reactor]) -> Element<'a, Message> {
    let mut lines = Column::new().width(260);

    for reactor in reactors {
        lines = lines.push(reactor_row(app, id, reactor));
    }

    popup::frame(container(lines).padding(8), style::POPUP_RADIUS)
}

fn reactor_row<'a>(app: &App, id: &str, reactor: &Reactor) -> Element<'a, Message> {
    let is_mine = reactor.id == ME;
    let own_id = app.own_id.clone().unwrap_or_default();

    let (person, name) = if is_mine {
        (own_id, String::from("You"))
    } else {
        (reactor.id.clone(), reactor.name.clone())
    };

    let mut words = column![ellipsis(name.clone(), 15.0, |colors| colors.text)];

    if is_mine {
        let hint = text("Click to remove")
            .size(12)
            .style(style::ink(|colors| colors.secondary));

        words = words.push(hint);
    }

    let line = row![
        avatar(app, &person, &name, REACTOR_AVATAR),
        words.width(Fill),
        text(reactor.emoji.clone()).font(EMOJI).size(20)
    ]
    .spacing(12)
    .align_y(Center);

    let take_back = Message::Act(
        String::from(id),
        MessageAction::React(String::new()),
    );

    button(line)
        .width(Fill)
        .padding([6, 10])
        .style(style::menu_entry)
        .on_press_maybe(is_mine.then_some(take_back))
        .into()
}

fn entry(message: &store::Message, action: MessageAction) -> Entry {
    let (shape, label) = match &action {
        MessageAction::SendAgain => (Icon::Send, "Try again"),
        MessageAction::Info => (Icon::Info, "Message info"),
        MessageAction::Reply => (Icon::Reply, "Reply"),
        MessageAction::ReplyPrivately => (Icon::Reply, "Reply privately"),
        MessageAction::OpenSender => {
            let label = format!("Message {}", message.sender_name);

            return Entry::new(Icon::Bubble, label, act(message, action));
        }
        MessageAction::React(_) | MessageAction::ShowReactors(_) => (Icon::Smile, "React"),
        MessageAction::Copy => (Icon::Copy, "Copy"),
        MessageAction::SaveAs => (Icon::Save, "Save as"),
        MessageAction::Forward => (Icon::Forward, "Forward"),
        MessageAction::ChoosePinTime | MessageAction::Pin(_) => (Icon::PinLine, "Pin"),
        MessageAction::Unpin => (Icon::Unpin, "Unpin"),
        MessageAction::Star => (Icon::StarLine, "Star"),
        MessageAction::Unstar => (Icon::Unstar, "Unstar"),
        MessageAction::Select => (Icon::Select, "Select"),
        MessageAction::AskReport | MessageAction::Report => (Icon::Report, "Report"),
        MessageAction::Edit => (Icon::Edit, "Edit"),
        MessageAction::Delete => (Icon::Delete, "Delete"),
    };

    Entry::new(shape, label, act(message, action))
}

fn act(message: &store::Message, action: MessageAction) -> Message {
    Message::Act(message.id.clone(), action)
}
