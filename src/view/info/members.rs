use iced::widget::{Column, button, container, row, text};
use iced::{Center, Element, Fill, Padding};

use super::super::avatar::avatar;
use super::super::click::on_press;
use super::super::ellipsis::ellipsis;
use super::super::over::over;
use super::super::{search, style};
use super::sections::{EDGE, heading};
use super::second_line;
use crate::phone::is_in_name;
use crate::app::{App, Info, InfoMessage, MEMBER_SEARCH, Menu, Message, open_menu};
use crate::whatsapp::{Group, Member};

const MEMBER_AVATAR: f32 = 43.0;
const ROW_HEIGHT: f32 = 59.0;
// a short list needs no search
const SEARCHED_FROM: usize = 10;

pub fn members<'a>(info: &'a Info, group: &'a Group, app: &'a App) -> Element<'a, Message> {
    let count = match group.members.len() {
        1 => String::from("1 member"),
        count => format!("{count} members"),
    };
    let mut list = Column::new().push(heading(count));

    if group.members.len() >= SEARCHED_FROM {
        let field = search::field(
            MEMBER_SEARCH,
            "Search members",
            &info.member_search,
            Message::Focus(MEMBER_SEARCH),
            |text| Message::Info(InfoMessage::SearchMembers(text)),
        );

        list = list.push(container(field).padding(Padding::from([0.0, EDGE]).bottom(8)));
    }

    let wanted = info.member_search.trim().to_lowercase();
    let mut found_count = 0;

    for member in &group.members {
        if is_in_name(&member.name, &wanted) || member.id.contains(&wanted) {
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
        .spacing(12)
        .align_y(Center);

    if member.is_admin {
        let mark = text("Admin")
            .size(12)
            .style(style::ink(|colors| colors.accent));

        line = line.push(mark);
    }

    let line = button(container(line).center_y(Fill))
        .width(Fill)
        .height(ROW_HEIGHT)
        .padding([0.0, EDGE])
        .style(style::menu_entry)
        .on_press_maybe((!member.is_me).then_some(Message::Nothing));

    // nothing can be done with myself
    if member.is_me {
        return line.into();
    }

    over(line, on_press(open_menu(Menu::Member(member.id.clone())))).into()
}
