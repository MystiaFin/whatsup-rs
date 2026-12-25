use iced::widget::{Column, button, column, row, text};
use iced::{Center, Element, Fill};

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
const EMOJI_SIZE: f32 = 24.0;
const REACTOR_AVATAR: f32 = 32.0;

pub fn view<'a>(message: &store::Message, is_group: bool) -> Element<'a, Message> {
    let now = chrono::Utc::now().timestamp();
    let mut entries = Vec::new();

    for action in actions_for(message, is_group, now) {
        entries.push(entry(message, action));
    }

    let entries = popup::entries(entries);

    if !can_be_answered(message) {
        return entries.into();
    }

    column![emoji_bar(message), popup::separator(), entries]
        .width(emoji_bar_width())
        .into()
}

// "+" for every other emoji belongs here, it comes with the emoji picker
pub fn emoji_bar<'a>(message: &store::Message) -> Element<'a, Message> {
    let mut bar = row![].align_y(Center);

    for emoji in USUAL_EMOJIS {
        let is_mine = message
            .reactions
            .iter()
            .any(|reaction| reaction.is_mine && reaction.emoji == emoji);

        // a second press takes it back
        let reaction = if is_mine { "" } else { emoji };
        let action = MessageAction::React(String::from(reaction));

        let emoji = button(text(emoji).font(EMOJI).size(EMOJI_SIZE))
            .padding([4, 6])
            .style(style::emoji_button(is_mine))
            .on_press(Message::Act(message.id.clone(), action));

        bar = bar.push(emoji);
    }

    bar.into()
}

// an emoji is a little wider than its size
fn emoji_bar_width() -> f32 {
    USUAL_EMOJIS.len() as f32 * (EMOJI_SIZE * 1.25 + 12.0)
}

pub fn unsent<'a>(message: &store::Message) -> Element<'a, Message> {
    let choices = [MessageAction::SendAgain, MessageAction::Delete];
    let entries = choices.map(|action| entry(message, action));

    popup::entries(entries.into()).into()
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

    popup::entries(times.into_iter().map(entry).collect()).into()
}

pub fn reactors<'a>(app: &App, id: &str, reactors: &[Reactor]) -> Element<'a, Message> {
    let mut lines = Column::new().width(260);

    for reactor in reactors {
        lines = lines.push(reactor_row(app, id, reactor));
    }

    lines.into()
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
        MessageAction::Delete => {
            return Entry::dangerous(Icon::Delete, "Delete", act(message, action));
        }
    };

    Entry::new(icon, label, act(message, action))
}

fn act(message: &store::Message, action: MessageAction) -> Message {
    Message::Act(message.id.clone(), action)
}
