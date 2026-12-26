use iced::widget::{Column, Row, Space, button, column, container, row, text, toggler};
use iced::{Center, Element, Fill, Padding};

use super::super::avatar::avatar;
use super::super::chat_menu;
use super::super::click::on_press_right;
use super::super::ellipsis::ellipsis;
use super::super::icon::{Icon, icon};
use super::super::over::over;
use super::super::popup::Entry;
use super::super::style::{self, Pick};
use super::shared::tile;
use crate::app::{
    App, ChatAction, Info, InfoMessage, Menu, Message, TIMERS, last_actions, open_menu_to,
};
use crate::store::{Chat, Collection, CommonGroup};

// from the edge of the page to its lines
pub const SIDE: f32 = 8.0;
// from there to what stands in them
pub const EDGE: f32 = 9.0;

const LINE_HEIGHT: f32 = 53.0;
const ICON_SIZE: f32 = 24.0;
const GROUP_HEIGHT: f32 = 59.0;
const GROUP_AVATAR: f32 = 43.0;

// one line of the page
struct Line<'a> {
    shape: Icon,
    label: String,
    // below the label
    details: Option<&'a str>,
    end: Option<Element<'a, Message>>,
    is_red: bool,
    // none when i am not allowed to
    message: Option<Message>,
}

impl<'a> Line<'a> {
    fn new(shape: Icon, label: impl Into<String>, message: Message) -> Self {
        Self {
            shape,
            label: label.into(),
            details: None,
            end: None,
            is_red: false,
            message: Some(message),
        }
    }

    fn with_count(self, count: u32) -> Self {
        let count = text(count.to_string())
            .size(13.5)
            .style(style::ink(|colors| colors.secondary));

        Self { end: Some(count.into()), ..self }
    }

    fn view(self) -> Element<'a, Message> {
        let (icon_color, text_color): (Pick, Pick) = if self.is_red {
            (|colors| colors.danger, |colors| colors.danger)
        } else {
            (|colors| colors.secondary, |colors| colors.text)
        };
        let details = self
            .details
            .map(|details| ellipsis(details, 12.5, |colors| colors.secondary));
        let words = column![ellipsis(self.label, 14.5, text_color)].push(details);
        let content = row![icon(self.shape, ICON_SIZE, icon_color), words]
            .push(self.end)
            .spacing(15)
            .align_y(Center);

        button(container(content).center_y(Fill))
            .width(Fill)
            .height(LINE_HEIGHT)
            .padding(Padding::from([0.0, EDGE]).left(EDGE + 15.0))
            .style(style::menu_entry)
            .on_press_maybe(self.message)
            .into()
    }
}

pub fn divider<'a>() -> Element<'a, Message> {
    let line = container(Space::new().width(Fill).height(1))
        .style(style::fill(|colors| colors.list_line));

    container(line).padding([8.0, EDGE]).into()
}

pub fn heading<'a>(words: String) -> Element<'a, Message> {
    let words = text(words)
        .size(13)
        .font(style::MEDIUM)
        .style(style::ink(|colors| colors.secondary));

    container(words)
        .padding(Padding::from([0.0, EDGE]).top(22).bottom(8))
        .into()
}

// photos, links and files, with the newest pictures
pub fn shared_part<'a>(info: &'a Info) -> Element<'a, Message> {
    let show = Message::Info(InfoMessage::ShowShared(Collection::Media));
    let line = Line::new(Icon::Photos, "Media, links and docs", show)
        .with_count(info.facts.shared_count);
    let tiles = info.facts.newest_media.iter().map(|id| tile(info, id));
    let tiles = (!info.facts.newest_media.is_empty())
        .then(|| container(Row::with_children(tiles).spacing(7)).padding([8, 15]));

    column![divider(), line.view()].push(tiles).into()
}

pub fn settings<'a>(app: &'a App, info: &'a Info) -> Element<'a, Message> {
    let starred = Message::Info(InfoMessage::ShowStarred);
    let starred = Line::new(Icon::StarLine, "Starred messages", starred)
        .with_count(info.facts.starred_count);
    let chat = app.chat(&info.id);

    column![divider(), starred.view()]
        .push(chat.map(mute_line))
        .push(chat.map(|_| timer_line(app, info)))
        .push(encryption_line(info))
        .into()
}

fn mute_line<'a>(chat: &Chat) -> Element<'a, Message> {
    let is_muted = chat.muted_until > chrono::Utc::now().timestamp();
    let unmute = Message::ActOnChat(chat.id.clone(), ChatAction::Unmute);
    let switch = toggler(is_muted)
        .size(20)
        .style(style::switch)
        // the whole line takes the click
        .on_toggle(|_is_on| Message::Nothing);
    let line = Line {
        end: Some(switch.into()),
        ..Line::new(Icon::Bell, "Mute notifications", unmute)
    };

    if is_muted {
        // the switch would take the click for itself
        let id = chat.id.clone();
        let unmute = move |_place| Message::ActOnChat(id.clone(), ChatAction::Unmute);

        return over(line.view(), on_press_right(unmute)).into();
    }

    // for how long opens below it
    let choose = open_menu_to(Menu::MuteTime(chat.id.clone()), true);

    over(line.view(), on_press_right(choose)).into()
}

fn timer_line<'a>(app: &App, info: &Info) -> Element<'a, Message> {
    let choose = Message::ActOnChat(info.id.clone(), ChatAction::ChooseTimer);
    let state = info.facts.timer.map(|current| {
        TIMERS
            .iter()
            .find(|(_, seconds)| *seconds == current)
            .map_or("On", |(label, _)| *label)
    });

    Line {
        details: state,
        message: actions(app, info).contains(&ChatAction::ChooseTimer).then_some(choose),
        ..Line::new(Icon::Timer, "Disappearing messages", Message::Nothing)
    }
    .view()
}

fn encryption_line<'a>(info: &Info) -> Element<'a, Message> {
    let show = Message::Info(InfoMessage::ShowEncryption);

    // everyone in a group has a code of their own
    let details = if info.id.ends_with("@g.us") {
        "Messages are end-to-end encrypted. Click for more."
    } else {
        "Messages are end-to-end encrypted. Click to verify."
    };

    Line {
        details: Some(details),
        ..Line::new(Icon::Lock, "Encryption", show)
    }
    .view()
}

pub fn common_groups<'a>(app: &'a App, info: &'a Info) -> Option<Element<'a, Message>> {
    let groups = &info.facts.groups;
    let title = match groups.len() {
        0 => return None,
        1 => String::from("1 group in common"),
        count => format!("{count} groups in common"),
    };
    let rows = groups.iter().map(|group| group_row(app, group));

    Some(column![divider(), heading(title), Column::with_children(rows)].into())
}

fn group_row<'a>(app: &App, group: &'a CommonGroup) -> Element<'a, Message> {
    let words = column![
        ellipsis(group.name.as_str(), 14.5, |colors| colors.text),
        ellipsis(group.members.as_str(), 12.5, |colors| colors.secondary)
    ]
    .spacing(2);
    let line = row![avatar(app, &group.id, &group.name, GROUP_AVATAR), words]
        .spacing(12)
        .align_y(Center);

    button(container(line).center_y(Fill))
        .width(Fill)
        .height(GROUP_HEIGHT)
        .padding([0.0, EDGE])
        .style(style::menu_entry)
        .on_press(Message::OpenPerson(group.id.clone()))
        .into()
}

// what the page can do with the chat, the menu above it asks the same
fn actions(app: &App, info: &Info) -> Vec<ChatAction> {
    let is_open = app.open_chat.as_ref().is_some_and(|open| open.id == info.id);

    if is_open {
        return app.open_chat_actions(&info.id, chrono::Utc::now().timestamp());
    }

    let is_blocked = app.is_blocked(&info.id);

    match app.chat(&info.id) {
        Some(chat) => [vec![ChatAction::Export], last_actions(chat, is_blocked)].concat(),
        None => crate::app::block_action(is_blocked).into_iter().collect(),
    }
}

pub fn last_part<'a>(app: &App, info: &Info) -> Option<Element<'a, Message>> {
    const ORDER: [ChatAction; 7] = [
        ChatAction::Export,
        ChatAction::Clear,
        ChatAction::LeaveGroup,
        ChatAction::Block,
        ChatAction::Unblock,
        ChatAction::Report,
        ChatAction::Delete,
    ];

    let offered = actions(app, info);
    let mut lines = Column::new().push(divider());

    if !ORDER.iter().any(|action| offered.contains(action)) {
        return None;
    }

    for action in ORDER {
        if offered.contains(&action) {
            lines = lines.push(action_line(info, action));
        }
    }

    Some(lines.into())
}

fn action_line<'a>(info: &Info, action: ChatAction) -> Element<'a, Message> {
    let Entry { icon, label, message, is_dangerous, .. } = chat_menu::entry(&info.id, action);
    let is_group = info.id.ends_with("@g.us");
    let label = match action {
        ChatAction::Report if is_group => String::from("Report group"),
        ChatAction::Report | ChatAction::Block | ChatAction::Unblock => {
            format!("{label} {}", info.name)
        }
        _ => label,
    };

    Line {
        is_red: is_dangerous,
        ..Line::new(icon, label, message)
    }
    .view()
}
