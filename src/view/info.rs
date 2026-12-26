use iced::widget::{Column, button, center_x, column, container, image, row, scrollable, text, text_input};
use iced::{Center, Element, Fill};

use super::avatar::avatar;
use super::chat_menu;
use super::click::on_press;
use super::ellipsis::ellipsis;
use super::hint::{hinted, icon_button};
use super::icon::{Icon, icon};
use super::over::over;
use super::popup::{self, Entry};
use super::{search, style, time};
use crate::app::{
    App, ChatAction, GroupAction, INFO_FIELD, Info, InfoEdit, InfoField, InfoMessage, MEMBER_SEARCH, Menu,
    Message, block_action, last_actions, mute_action, open_menu,
};
use crate::whatsapp::{Group, Member};

const HEADER_HEIGHT: f32 = 64.0;
const PICTURE_SIZE: f32 = 200.0;
const MEMBER_AVATAR: f32 = 40.0;
const SIDE: f32 = 24.0;
// a short list needs no search
const SEARCHED_FROM: usize = 10;

pub fn panel<'a>(app: &'a App, info: &'a Info) -> Element<'a, Message> {
    let is_group = info.id.ends_with("@g.us");
    let close = icon_button(Icon::Close, "Close", Message::HidePanel);
    let title = if is_group { "Group info" } else { "Contact info" };
    let title = text(title).size(16).font(style::MEDIUM);

    let header = container(row![close, title].spacing(12).align_y(Center))
        .height(HEADER_HEIGHT)
        .padding([0, 12])
        .align_y(Center);

    let open_chat = app.open_chat.as_ref().filter(|chat| chat.id == info.id);
    let group = open_chat.and_then(|chat| chat.group.as_ref());

    let mut content = Column::new().spacing(18).padding(iced::Padding::ZERO.bottom(24));
    content = content.push(picture(app, info));

    content = match group {
        Some(group) => content
            .push(group_head(info, group))
            .push(description(info, group))
            .push(actions(app, info))
            .push(members(info, group, app)),
        None => content
            .push(person_head(info))
            .push(info.about.as_deref().map(about))
            .push(actions(app, info)),
    };

    let content = scrollable(content)
        .direction(style::scrollbar_of(6.0))
        .height(Fill)
        .style(style::hidden_scrollbar);

    column![header, content].height(Fill).into()
}

fn picture<'a>(app: &App, info: &Info) -> Element<'a, Message> {
    let picture = match &info.picture {
        Some(picture) => image(picture)
            .width(PICTURE_SIZE)
            .height(PICTURE_SIZE)
            .into(),
        None => avatar(app, &info.id, &info.name, PICTURE_SIZE),
    };

    center_x(picture).into()
}

fn person_head(info: &Info) -> Element<'_, Message> {
    let mut lines = column![name_line(&info.name)].spacing(4).align_x(Center);

    // a private id says nothing to anybody
    if let Some(number) = info.id.strip_suffix("@s.whatsapp.net") {
        let number = format!("+{number}");

        if number != info.name {
            lines = lines.push(second_line(number));
        }
    }

    container(lines).center_x(Fill).padding([0, 24]).into()
}

fn name_line(name: &str) -> Element<'_, Message> {
    text(name).size(22).center().into()
}

fn second_line<'a>(words: String) -> Element<'a, Message> {
    text(words)
        .size(15)
        .center()
        .style(style::ink(|colors| colors.secondary))
        .into()
}

fn group_head<'a>(info: &'a Info, group: &'a Group) -> Element<'a, Message> {
    let count = match group.members.len() {
        1 => String::from("Group · 1 member"),
        count => format!("Group · {count} members"),
    };

    let name = match &info.edit {
        Some(edit) if edit.field == InfoField::Name => edit_line(edit, "Group name"),
        _ if group.i_can_edit => {
            with_edit_button(name_line(&info.name), InfoMessage::Edit(InfoField::Name))
        }
        _ => name_line(&info.name),
    };

    let mut lines = column![name, second_line(count)].spacing(4).align_x(Center);

    if group.i_can_edit {
        let change = button(text("Change picture").size(14))
            .style(style::plain_button)
            .on_press(Message::ActOnGroup(GroupAction::ChoosePicture));

        lines = lines.push(change);
    }

    container(lines).center_x(Fill).padding([0.0, SIDE]).into()
}

fn description<'a>(info: &'a Info, group: &'a Group) -> Element<'a, Message> {
    let mut lines = Column::new().spacing(6);

    let shown: Option<Element<'a, Message>> = match (&info.edit, &group.description) {
        (Some(edit), _) if edit.field == InfoField::Description => {
            Some(edit_line(edit, "Group description"))
        }
        (_, Some(description)) => {
            let words = text(description).size(15).width(Fill).into();

            Some(if group.i_can_edit {
                with_edit_button(words, InfoMessage::Edit(InfoField::Description))
            } else {
                words
            })
        }
        (_, None) if group.i_can_edit => {
            let add = button(text("Add group description").size(15))
                .padding(0)
                .style(style::plain_button)
                .on_press(Message::Info(InfoMessage::Edit(InfoField::Description)));

            Some(add.into())
        }
        (_, None) => None,
    };

    lines = lines.push(shown);

    if let Some(created_at) = group.created_at {
        let by = if group.created_by.is_empty() {
            String::new()
        } else {
            format!(" by {}", group.created_by)
        };
        let created = format!("Created{by}, {}", time::full_label(created_at));
        let created = text(created)
            .size(13)
            .style(style::ink(|colors| colors.secondary));

        lines = lines.push(created);
    }

    container(lines).padding([0.0, SIDE]).into()
}

fn about(about: &str) -> Element<'_, Message> {
    let label = text("About")
        .size(14)
        .style(style::ink(|colors| colors.secondary));

    container(column![label, text(about).size(15)].spacing(6))
        .padding([0.0, SIDE])
        .into()
}

fn with_edit_button(words: Element<'_, Message>, edit: InfoMessage) -> Element<'_, Message> {
    let edit = button(icon(Icon::Edit, 18.0, |colors| colors.secondary))
        .padding(6)
        .style(style::round_button)
        .on_press(Message::Info(edit));
    let edit = hinted(edit, "Edit");

    row![container(words), edit].spacing(6).align_y(Center).into()
}

fn edit_line<'a>(edit: &'a InfoEdit, hint: &'static str) -> Element<'a, Message> {
    let field = text_input(hint, &edit.text)
        .id(INFO_FIELD)
        .on_input(|text| Message::Info(InfoMessage::Type(text)))
        .on_submit(Message::Info(InfoMessage::Save))
        .size(15)
        .padding(0)
        .style(style::search_input);
    let field = container(field)
        .padding([10, 14])
        .width(Fill)
        .style(style::search_field);

    let small_button = |shape, label, message| {
        let button = button(icon(shape, 20.0, |colors| colors.secondary))
            .padding(6)
            .style(style::round_button)
            .on_press(Message::Info(message));

        hinted(button, label)
    };

    row![
        field,
        small_button(Icon::Tick, "Save", InfoMessage::Save),
        small_button(Icon::Close, "Cancel", InfoMessage::StopEditing)
    ]
    .spacing(4)
    .align_y(Center)
    .into()
}

fn actions<'a>(app: &App, info: &Info) -> Element<'a, Message> {
    let id = info.id.as_str();
    let is_open = app.open_chat.as_ref().is_some_and(|chat| chat.id == id);
    let is_blocked = app.is_blocked(id);
    let mut lines = Column::new();

    if !is_open {
        let write = Message::OpenPerson(String::from(id));

        lines = lines.push(popup::entry_row(Entry::new(Icon::Bubble, "Message", write)));
    }

    // someone from a group can have no chat yet
    let Some(chat) = app.chat(id) else {
        if let Some(action) = block_action(is_blocked) {
            lines = lines.push(popup::entry_row(chat_menu::entry(id, action)));
        }

        return container(lines).padding([0, 12]).into();
    };

    let mute = chat_menu::entry(id, mute_action(chat, chrono::Utc::now().timestamp()));

    // the times to choose from open below it
    lines = lines.push(if matches!(mute.message, Message::ActOnChat(_, ChatAction::ChooseMuteTime)) {
        let open = on_press(open_menu(Menu::MuteTime(String::from(id))));

        over(popup::entry_row(mute), open).into()
    } else {
        popup::entry_row(mute)
    });

    for action in last_actions(chat, is_blocked) {
        lines = lines.push(popup::entry_row(chat_menu::entry(id, action)));
    }

    container(lines).padding([0, 12]).into()
}

fn members<'a>(info: &'a Info, group: &'a Group, app: &'a App) -> Element<'a, Message> {
    let mut list = Column::new().padding([0, 12]);

    if group.members.len() >= SEARCHED_FROM {
        let field = search::field(
            MEMBER_SEARCH,
            "Search members",
            &info.member_search,
            Message::Focus(MEMBER_SEARCH),
            |text| Message::Info(InfoMessage::SearchMembers(text)),
        );

        list = list.push(container(field).padding([8, 12]));
    }

    let wanted = info.member_search.trim().to_lowercase();
    let mut found_count = 0;

    for member in &group.members {
        if member.name.to_lowercase().contains(&wanted) || member.id.contains(&wanted) {
            list = list.push(member_row(app, member));
            found_count += 1;
        }
    }

    if found_count == 0 {
        list = list.push(container(second_line(String::from("No members found"))).padding(12));
    }

    list.into()
}

fn member_row<'a>(app: &'a App, member: &'a Member) -> Element<'a, Message> {
    let name = if member.is_me { "You" } else { &member.name };
    let picture = avatar(app, &member.id, name, MEMBER_AVATAR);

    let mut line = row![picture, ellipsis(name, 15.0, |colors| colors.text)]
        .spacing(14)
        .align_y(Center);

    if member.is_admin {
        let mark = text("Admin")
            .size(12)
            .style(style::ink(|colors| colors.accent));

        line = line.push(mark);
    }

    let line = button(line)
        .width(Fill)
        .padding([6, 12])
        .style(style::menu_entry)
        .on_press_maybe((!member.is_me).then_some(Message::Nothing));

    // nothing can be done with myself
    if member.is_me {
        return line.into();
    }

    over(line, on_press(open_menu(Menu::Member(member.id.clone())))).into()
}
