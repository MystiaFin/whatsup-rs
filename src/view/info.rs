mod members;
mod pages;
mod sections;
mod shared;

use iced::widget::{Column, button, center_x, column, container, image, row, text};
use iced::{Center, Element, Fill, Padding};

use super::avatar::avatar;
use super::hint::{hinted, icon_button};
use super::icon::{Icon, icon};
use super::{page, style, time};
use crate::app::{
    App, CallMessage, ContactMessage, GroupAction, INFO_FIELD, Info, InfoEdit, InfoField, InfoMessage, InfoPage,
    Message, SearchMessage,
};
use crate::whatsapp::Group;

use self::members::members;
use self::sections::{SIDE, about_part, business_part, common_groups, divider, last_part, phone_of, settings, shared_part};

const PICTURE_SIZE: f32 = 109.0;
const ACTION_WIDTH: f32 = 54.0;
const ACTION_HEIGHT: f32 = 43.0;
const ABOVE_DIVIDER: Padding = Padding {
    top: 0.0,
    right: 16.0,
    bottom: 26.0,
    left: 16.0,
};

pub fn panel<'a>(app: &'a App, info: &'a Info) -> Element<'a, Message> {
    match &info.page {
        None => first_page(app, info),
        Some(InfoPage::Shared(page)) => shared::view(info, page),
        Some(InfoPage::Starred(messages)) => pages::starred(info, messages),
        Some(InfoPage::Encryption(code)) => pages::encryption(info, code.as_ref()),
    }
}

fn first_page<'a>(app: &'a App, info: &'a Info) -> Element<'a, Message> {
    let is_group = info.id.ends_with("@g.us");
    let title = if is_group { "Group info" } else { "Contact info" };
    let edit = (app.can_name(&info.id) && info.facts.is_saved).then(|| {
        let edit = Message::Contact(ContactMessage::Edit(info.id.clone()));

        icon_button(Icon::Edit, "Edit contact", edit)
    });
    let header = page::closed_by(title, edit);

    let open_chat = app.open_chat.as_ref().filter(|chat| chat.id == info.id);
    let group = open_chat.and_then(|chat| chat.group.as_ref());

    let head = match group {
        Some(group) => group_head(info, group),
        None => person_head(info),
    };
    let words = match group {
        Some(group) => Some(description(info, group)),
        None => info.business.as_ref().map(business_part),
    };
    let everyone = group.map(|group| column![divider(), members(info, group, app)]);

    let content = column![picture(app, info), head, buttons(app, info)]
        .push(words)
        .push(shared_part(info))
        .push(settings(app, info))
        .push(about_part(info))
        .push(common_groups(app, info))
        .push(everyone)
        .push(last_part(app, info))
        .padding(Padding::from([0.0, SIDE]).top(25).bottom(16));

    column![header, page::scrolled(content)].height(Fill).into()
}

// what can be done with them, below the name
fn buttons<'a>(app: &App, info: &Info) -> Element<'a, Message> {
    let is_open = app.open_chat.as_ref().is_some_and(|chat| chat.id == info.id);
    let mut line = row![].spacing(14);

    if !is_open {
        let write = Message::OpenPerson(info.id.clone());

        line = line.push(labeled_button(Icon::Bubble, "Message", write));
    }

    // someone new is more likely to be saved than to be called
    if app.can_name(&info.id) && !info.facts.is_saved {
        let add = Message::Contact(ContactMessage::Edit(info.id.clone()));
        let share = Message::ShareContact(info.id.clone());

        line = line
            .push(labeled_button(Icon::AddPersonLine, "Add", add))
            .push(labeled_button(Icon::Forward, "Share", share));

        return center_x(line).padding(Padding::ZERO.top(16).bottom(30)).into();
    }

    if app.can_call(&info.id) {
        let call = Message::Call(CallMessage::Start(info.id.clone()));

        line = line.push(labeled_button(Icon::Call, "Voice", call));
    }

    if is_open {
        let search = Message::Search(SearchMessage::ShowInChat);

        line = line.push(labeled_button(Icon::Search, "Search", search));
    }

    center_x(line).padding(Padding::ZERO.top(16).bottom(30)).into()
}

fn labeled_button<'a>(shape: Icon, label: &'a str, message: Message) -> Element<'a, Message> {
    let sign = container(icon(shape, 22.0, |colors| colors.text)).center(Fill);
    let button = button(sign)
        .width(ACTION_WIDTH)
        .height(ACTION_HEIGHT)
        .padding(0)
        .style(style::page_button)
        .on_press(message);

    column![button, text(label).size(12)].spacing(7).align_x(Center).into()
}

fn picture<'a>(app: &App, info: &Info) -> Element<'a, Message> {
    let picture = match &info.picture {
        Some(picture) => image(picture)
            .width(PICTURE_SIZE)
            .height(PICTURE_SIZE)
            .into(),
        None => avatar(app, &info.id, &info.name, PICTURE_SIZE),
    };

    let picture = button(picture)
        .padding(0)
        .style(style::bare_button)
        .on_press(Message::Info(InfoMessage::Enlarge));

    center_x(picture).padding(Padding::ZERO.bottom(16)).into()
}

fn person_head(info: &Info) -> Element<'_, Message> {
    let mut lines = column![name_line(&info.name)].spacing(8).align_x(Center);

    let phone = phone_of(&info.id).filter(|phone| *phone != info.name);
    let category = info.business.as_ref().and_then(|business| business.category.clone());

    lines = lines.push(phone.map(second_line)).push(category.map(second_line));

    container(lines).center_x(Fill).into()
}

fn name_line(name: &str) -> Element<'_, Message> {
    text(name).size(22).center().into()
}

fn second_line<'a>(words: String) -> Element<'a, Message> {
    text(words)
        .size(14.5)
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

    let mut lines = column![name, second_line(count)].spacing(8).align_x(Center);

    if group.i_can_edit {
        let change = button(text("Change picture").size(14))
            .style(style::plain_button)
            .on_press(Message::ActOnGroup(GroupAction::ChoosePicture));

        lines = lines.push(change);
    }

    container(lines).center_x(Fill).into()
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

    container(lines).padding(ABOVE_DIVIDER).into()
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
    page::edit_line(
        INFO_FIELD,
        hint,
        &edit.text,
        |text| Message::Info(InfoMessage::Type(text)),
        Message::Info(InfoMessage::Save),
        Message::Info(InfoMessage::StopEditing),
    )
}

