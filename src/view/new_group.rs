use iced::widget::{Column, Row, button, center, center_x, checkbox, column, container, image, row, text};
use iced::{Center, Element, Fill};

use super::avatar::avatar;
use super::ellipsis::ellipsis;
use super::hint::hinted;
use super::icon::{Icon, icon};
use super::new_chat::contact_line;
use super::{page, search, style};
use crate::app::{
    App, GROUP_NAME, GROUP_SEARCH, GroupDetails, Message, NewGroup, NewGroupMessage, TIMERS, sections,
};
use crate::store::Contact;

const PICTURE: f32 = 120.0;
const CHIP: f32 = 26.0;
const WIDEST_CHIP_NAME: f32 = 110.0;

pub fn view<'a>(app: &'a App, page: &'a NewGroup) -> Element<'a, Message> {
    match &page.details {
        Some(details) => details_page(page, details),
        None => members_page(app, page),
    }
}

fn members_page<'a>(app: &'a App, page: &'a NewGroup) -> Element<'a, Message> {
    let field = search::field(
        GROUP_SEARCH,
        "Search name or number",
        &page.search,
        Message::Focus(GROUP_SEARCH),
        |text| Message::NewGroup(NewGroupMessage::Search(text)),
    );

    let mut chips = Row::new().spacing(6);

    for member in &page.members {
        chips = chips.push(chip(app, member));
    }

    let mut list = Column::new().padding([0, 10]);

    for (letter, contacts) in sections(&page.contacts, &page.search) {
        list = list.push(page::letter(letter));

        for contact in contacts {
            if app.own_id.as_ref() != Some(&contact.id) {
                list = list.push(choice(app, page, contact));
            }
        }
    }

    let has_members = !page.members.is_empty();
    let next = Message::NewGroup(NewGroupMessage::ShowDetails);
    let chosen = has_members.then(|| container(chips.wrap()).padding([8, 18]));

    column![
        page::led_back_by("Add group members", Message::LeaveSidePage),
        container(field).padding([4, 18]),
    ]
    .push(chosen)
    .push(page::scrolled(list))
    .push(has_members.then(|| page::main_button("Next", Some(next))))
    .into()
}

fn chip<'a>(app: &'a App, member: &'a Contact) -> Element<'a, Message> {
    let name = container(ellipsis(member.name.as_str(), 13.0, |colors| colors.text).shrink())
        .max_width(WIDEST_CHIP_NAME);
    let line = row![
        avatar(app, &member.id, &member.name, CHIP),
        name,
        icon(Icon::Close, 14.0, |colors| colors.secondary)
    ]
    .spacing(6)
    .align_y(Center);

    button(line)
        .padding([2, 8])
        .style(style::chip(false))
        .on_press(toggle(member))
        .into()
}

fn choice<'a>(app: &'a App, page: &NewGroup, contact: &'a Contact) -> Element<'a, Message> {
    let mark = checkbox(page.has(contact)).size(18).style(style::check_mark);
    let line = row![mark, contact_line(app, contact)].spacing(14).align_y(Center);

    page::wide_row(line, toggle(contact))
}

fn toggle(contact: &Contact) -> Message {
    Message::NewGroup(NewGroupMessage::Toggle(contact.clone()))
}

fn details_page<'a>(page: &NewGroup, details: &'a GroupDetails) -> Element<'a, Message> {
    let create = Message::NewGroup(NewGroupMessage::Create);
    let name = page::form_field(
        "Group name",
        Some(GROUP_NAME),
        &details.name,
        Some(|text| Message::NewGroup(NewGroupMessage::Name(text))),
        create.clone(),
    );
    let count = match page.members.len() {
        1 => String::from("1 member and you"),
        count => format!("{count} members and you"),
    };
    let count = text(count)
        .size(13)
        .style(style::ink(|colors| colors.secondary));

    let is_whole = !details.name.trim().is_empty() && !details.is_creating;
    let label = if details.is_creating { "Creating" } else { "Create group" };
    let content = column![
        picture(details),
        center_x(count),
        name,
        timers(details),
        page::main_button(label, is_whole.then_some(create))
    ]
    .spacing(18);

    column![
        page::led_back_by("New group", Message::LeaveSidePage),
        page::scrolled(container(content).padding([10, 21]))
    ]
    .into()
}

fn picture(details: &GroupDetails) -> Element<'_, Message> {
    let shown: Element<'_, Message> = match &details.picture {
        Some(picture) => image(&picture.shown).width(PICTURE).height(PICTURE).into(),
        None => container(center(icon(Icon::Photo, 36.0, |colors| colors.secondary)))
            .width(PICTURE)
            .height(PICTURE)
            .style(style::empty_picture)
            .into(),
    };
    let choose = button(shown)
        .padding(0)
        .style(style::bare_button)
        .on_press(Message::NewGroup(NewGroupMessage::ChoosePicture));

    center_x(hinted(choose, "Choose a picture")).into()
}

fn timers(details: &GroupDetails) -> Element<'_, Message> {
    let label = text("Disappearing messages")
        .size(13)
        .style(style::ink(|colors| colors.secondary));
    let mut choices = Row::new().spacing(6);

    for (label, seconds) in TIMERS {
        let choice = button(text(label).size(13))
            .padding([6, 12])
            .style(style::chip(details.timer == seconds))
            .on_press(Message::NewGroup(NewGroupMessage::Timer(seconds)));

        choices = choices.push(choice);
    }

    column![label, choices.wrap()].spacing(8).width(Fill).into()
}
