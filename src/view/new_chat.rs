use iced::widget::{Column, button, center, column, container, row, text, text_input};
use iced::{Center, Element, Fill};

use super::avatar::avatar;
use super::ellipsis::ellipsis;
use super::hint::{hinted, icon_button};
use super::icon::{Icon, icon};
use super::page::{self, SIGN};
use super::spinner::spinner;
use super::{search, style};
use crate::app::{
    App, ContactMessage, Message, NEW_CHAT_SEARCH, NUMBER_FIELD, NewChat, NewChatMessage,
    NewGroupMessage, Shortcut, sections,
};
use crate::store::Contact;
use crate::whatsapp::read_number;

const DIGITS: [[&str; 3]; 4] = [["1", "2", "3"], ["4", "5", "6"], ["7", "8", "9"], ["+", "0", ""]];
const KEY_WIDTH: f32 = 76.0;
const KEY_HEIGHT: f32 = 52.0;

pub fn view<'a>(app: &'a App, page: &'a NewChat) -> Element<'a, Message> {
    if let Some(number) = &page.number {
        return number_page(page, number);
    }

    let show_number = Message::NewChat(NewChatMessage::ShowNumber);
    let header = page::header(
        icon_button(Icon::Back, "Back", Message::LeaveSidePage),
        "New chat",
        Some(icon_button(Icon::Dialpad, "Phone number", show_number)),
    );
    let field = search::field(
        NEW_CHAT_SEARCH,
        "Search name, number or @username",
        &page.search,
        Message::Focus(NEW_CHAT_SEARCH),
        |text| Message::NewChat(NewChatMessage::Search(text)),
    );
    let field = container(field).padding([4, 18]);

    column![header, field, page::scrolled(people(app, page))].into()
}

fn people<'a>(app: &'a App, page: &'a NewChat) -> Element<'a, Message> {
    let mut list = Column::new().padding([10, 10]);
    let is_searched = !page.search.trim().is_empty();

    if !is_searched {
        let new_group = Message::NewGroup(NewGroupMessage::Open);
        let new_contact = Message::Contact(ContactMessage::New);

        list = list
            .push(page::action_row(Icon::AddGroup, "New group", new_group))
            .push(page::action_row(Icon::AddPerson, "New contact", new_contact))
            .push(own_row(app));
    }

    let sections = sections(&page.contacts, &page.search);
    let has_found = !sections.is_empty();

    for (letter, contacts) in sections {
        list = list.push(page::letter(letter));

        for contact in contacts {
            // it stands above already
            if app.own_id.as_ref() == Some(&contact.id) {
                continue;
            }

            let start = Message::NewChat(NewChatMessage::Start(contact.id.clone()));

            list = list.push(page::wide_row(contact_line(app, contact), start));
        }
    }

    if let Some(wanted) = stranger(&page.search) {
        list = list.push(look_up_row(page, wanted));
    } else if !has_found {
        list = list.push(page::quiet_words(if is_searched { "No contacts found" } else { "No contacts yet" }));
    }

    list.into()
}

pub fn contact_line<'a>(app: &'a App, contact: &'a Contact) -> Element<'a, Message> {
    row![
        avatar(app, &contact.id, &contact.name, SIGN),
        ellipsis(contact.name.as_str(), 15.0, |colors| colors.text)
    ]
    .spacing(14)
    .align_y(Center)
    .into()
}

// none until this device knows whom it belongs to
fn own_row(app: &App) -> Option<Element<'_, Message>> {
    let id = app.own_id.as_ref()?;
    let name = app.shown_name(id, &app.own_name());
    let details = text("Message yourself")
        .size(13)
        .style(style::ink(|colors| colors.secondary));
    let names = column![ellipsis(name.clone(), 15.0, |colors| colors.text), details].spacing(3);
    let line = row![avatar(app, id, &name, SIGN), names].spacing(14).align_y(Center);

    Some(page::wide_row(line, Message::NewChat(NewChatMessage::Start(id.clone()))))
}

// a number or a name that can be looked up, whoever has it need not be a contact
fn stranger(text: &str) -> Option<&str> {
    let text = text.trim();
    let is_username = text.len() > 3 && text.starts_with('@');

    (is_username || read_number(text).is_some()).then_some(text)
}

fn look_up_row<'a>(page: &NewChat, wanted: &'a str) -> Element<'a, Message> {
    let sign: Element<'a, Message> = if page.looked_up.is_some() {
        spinner(20.0, |colors| colors.secondary).into()
    } else {
        icon(Icon::Search, 22.0, |colors| colors.secondary).into()
    };
    let words = ellipsis(format!("Look up {wanted} on WhatsApp"), 15.0, |colors| colors.text);
    let line = row![container(sign).center(SIGN), words].spacing(14).align_y(Center);

    page::wide_row(line, Message::NewChat(NewChatMessage::LookUp(String::from(wanted))))
}

fn number_page<'a>(page: &'a NewChat, number: &'a str) -> Element<'a, Message> {
    let type_text = |text| Message::NewChat(NewChatMessage::TypeNumber(text));
    let look_up = Message::NewChat(NewChatMessage::LookUp(String::from(number)));

    let field = text_input("+62 812 3456 7890", number)
        .id(NUMBER_FIELD)
        .on_input(type_text)
        .on_submit(look_up.clone())
        .size(22)
        .align_x(Center)
        .padding([10, 14])
        .style(style::form_input);

    let mut keys = Column::new().spacing(8).align_x(Center);

    for line in DIGITS {
        let mut keys_in_line = row![].spacing(8);

        for digit in line {
            keys_in_line = keys_in_line.push(if digit.is_empty() {
                let mut shorter = String::from(number);
                shorter.pop();

                hinted(key(icon(Icon::Back, 20.0, |colors| colors.text), type_text(shorter)), "Delete")
            } else {
                key(text(digit).size(20), type_text(format!("{number}{digit}")))
            });
        }

        keys = keys.push(keys_in_line);
    }

    let is_waiting = page.looked_up.is_some();
    let label = if is_waiting { "Looking it up" } else { "Chat" };
    let is_whole = read_number(number).is_some() && !is_waiting;
    let content = column![
        field,
        container(keys).center_x(Fill).padding([16, 0]),
        page::main_button(label, is_whole.then_some(look_up))
    ];

    column![
        page::led_back_by("Phone number", Message::LeaveSidePage),
        page::scrolled(container(content).padding([10, 18]))
    ]
    .into()
}

fn key<'a>(content: impl Into<Element<'a, Message>>, message: Message) -> Element<'a, Message> {
    button(center(content))
        .width(KEY_WIDTH)
        .height(KEY_HEIGHT)
        .padding(0)
        .style(style::key)
        .on_press(message)
        .into()
}

// beside the title of the list
pub fn open_button<'a>() -> Element<'a, Message> {
    let button = button(icon(Icon::NewChat, 22.0, |colors| colors.on_accent))
        .padding(7)
        .style(style::new_chat_button)
        .on_press(Shortcut::NewChat.message());

    super::hint::hinted_with(button, "New chat", Shortcut::NewChat)
}
