use iced::widget::{Column, Row, button, column, container, row, text};
use iced::{Alignment, Center, Element, Fill};

use super::avatar::avatar;
use super::ellipsis::ellipsis;
use super::emoji::EMOJI;
use super::icon::Icon;
use super::popup::{self, Entry};
use super::style;
use crate::app::{App, Message, MessageAction, actions_for, can_be_answered};
use crate::store::{self, ME, Reactor};
use crate::whatsapp::PinDuration;

const USUAL_EMOJIS: [&str; 6] = ["👍", "❤️", "😂", "😮", "😢", "🙏"];
const EMOJI_SIZE: f32 = 16.0;
// an emoji with the room around it
pub const CELL: f32 = 31.0;
pub const PILL_HEIGHT: f32 = 37.0;
pub const PILL_EDGE: f32 = 2.0;
const PILL_GAP: f32 = 5.0;
const REACTOR_AVATAR: f32 = 32.0;

// two boxes, their edges are level on the side of the bubble
pub fn view<'a>(message: &store::Message, is_group: bool, opens_left: bool) -> Element<'a, Message> {
    let now = chrono::Utc::now().timestamp();
    let mut entries = Vec::new();
    let mut last_entries = Vec::new();

    for action in actions_for(message, is_group, now) {
        let is_last = matches!(action, MessageAction::AskReport | MessageAction::Delete);
        let group = if is_last { &mut last_entries } else { &mut entries };

        group.push(entry(message, action));
    }

    let menu = popup::menu(vec![entries, last_entries]);

    if !can_be_answered(message) {
        return menu;
    }

    let side = if opens_left {
        Alignment::End
    } else {
        Alignment::Start
    };

    column![reaction_pill(message), menu]
        .spacing(PILL_GAP)
        .align_x(side)
        .into()
}

pub fn reaction_pill<'a>(message: &store::Message) -> Element<'a, Message> {
    pill(emoji_row(message))
}

pub fn pill<'a>(line: Row<'a, Message>) -> Element<'a, Message> {
    let line = container(line)
        .padding([0.0, PILL_EDGE])
        .center_y(PILL_HEIGHT);

    popup::frame(line, PILL_HEIGHT / 2.0)
}

pub fn emoji_row<'a>(message: &store::Message) -> Row<'a, Message> {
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
    let (icon, label) = match &action {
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

    Entry::new(icon, label, act(message, action))
}

fn act(message: &store::Message, action: MessageAction) -> Message {
    Message::Act(message.id.clone(), action)
}
