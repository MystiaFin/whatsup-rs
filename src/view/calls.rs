mod info;

use iced::widget::{Column, Row, button, column, container, row, scrollable, text};
use iced::{Center, Element, Fill, Padding};

use super::avatar::avatar;
use super::click::on_press_right;
use super::dialog::Choice;
use super::ellipsis::ellipsis;
use super::hint::{hinted, hinted_above, icon_button};
use super::icon::{Icon, icon};
use super::over::over;
use super::popup::{self, Entry};
use super::sidebar::{AVATAR_SIZE, HEADER_HEIGHT};
use super::style::Pick;
use super::{chat_selection, dialog, new_chat, page, search, sidebar, style, time};
use crate::app::{
    App, CALLS_SEARCH, CallGroup, CallMessage, CallsMessage, CallsPage, ChatAction, ChatMessage, FORWARD_SEARCH, Menu, Message,
    NewCallDialog, PersonFor, SettingsMessage, SidePage, open_menu_to, sections,
};
use crate::phone::{format_phone, is_in_name};
use crate::store::{Call, Contact};

pub use info::beside_list;

const LIST_HEIGHT: f32 = 340.0;

pub fn view<'a>(app: &'a App, page: &'a CallsPage) -> Element<'a, Message> {
    let header = if page.selection.is_some() { selection_header(page) } else { header() };
    let field = search::field(
        CALLS_SEARCH,
        "Search name, number or @username",
        &page.search,
        Message::Focus(CALLS_SEARCH),
        |text| Message::Calls(CallsMessage::Search(text)),
    );
    let field = container(field).padding(Padding::from([0, 20]).top(3));
    let hint = (!app.has_notifications && !app.hides_notification_hint).then(notification_hint);

    column![header, field].push(hint).push(page::scrolled(list(app, page))).into()
}

// a main page like the list of chats, so nothing leads back
fn header<'a>() -> Element<'a, Message> {
    let title = text("Calls").size(22).width(Fill);
    let menu = container(icon(Icon::Dots, 24.0, |colors| colors.text)).padding(8);
    let menu = over(menu, on_press_right(open_menu_to(Menu::Calls, true)));
    let choose = button(icon(Icon::AddCall, 24.0, |colors| colors.on_accent))
        .padding(8)
        .style(style::new_chat_button)
        .on_press(Message::Calls(CallsMessage::Choose(PersonFor::Call)));

    container(row![title, hinted(menu, "Menu"), hinted(choose, "New call")].spacing(14).align_y(Center))
        .height(HEADER_HEIGHT)
        .padding([0, 20])
        .align_y(Center)
        .into()
}

fn selection_header(page: &CallsPage) -> Element<'_, Message> {
    let groups = page.selected_groups();
    let stop = Message::Calls(CallsMessage::StopSelecting);
    let count = text(format!("{} selected", groups.len())).size(16).font(style::MEDIUM).width(Fill);
    let ids: Vec<String> = groups.iter().flat_map(CallGroup::ids).collect();
    let delete = (!ids.is_empty())
        .then(|| icon_button(Icon::Delete, "Delete", Message::Calls(CallsMessage::AskDelete(ids))));

    container(row![icon_button(Icon::Close, "Cancel", stop), count].push(delete).spacing(4).align_y(Center))
        .height(HEADER_HEIGHT)
        .padding([0, 12])
        .align_y(Center)
        .into()
}

// the setting of this app is off, so a call makes no sound that is noticed
fn notification_hint<'a>() -> Element<'a, Message> {
    let turn_on = button(text("Turn on").size(14).font(style::BOLD).style(style::ink(|colors| colors.chip_active_text)))
        .padding(0)
        .style(style::bare_button)
        .on_press(Message::Settings(SettingsMessage::Notify(true)));
    let words = row![text("Notifications are off.").size(14), turn_on].spacing(4).width(Fill);
    let close = icon_button(Icon::Close, "Close", Message::Calls(CallsMessage::HideNotificationHint));
    let line = row![icon(Icon::BellOff, 34.0, |colors| colors.accent), words, close].spacing(16).align_y(Center);
    let hint = container(line)
        .height(60)
        .padding(Padding::ZERO.left(16).right(8))
        .align_y(Center)
        .style(style::hint_line);

    container(hint).padding(Padding::ZERO.top(14).left(12).right(12)).into()
}

fn list<'a>(app: &'a App, page: &'a CallsPage) -> Element<'a, Message> {
    let wanted = page.search.trim().to_lowercase();
    let mut groups = page.groups();

    groups.retain(|group| is_wanted(group.newest(), &wanted));

    let calls: Element<'_, Message> = if groups.is_empty() {
        page::quiet_words(if page.calls.is_empty() { "No calls yet" } else { "No calls found" })
    } else {
        let rows = groups.iter().map(|group| call_row(app, page, group));

        column![section_title("Recent")].extend(rows).spacing(4).into()
    };

    // only calls can be found and marked
    let is_whole = wanted.is_empty() && page.selection.is_none();

    Column::new()
        .push(is_whole.then(|| favorites(app, page)))
        .push(calls)
        .padding([4, 10])
        .into()
}

fn section_title<'a>(title: &'a str) -> Element<'a, Message> {
    container(text(title).size(16).font(style::MEDIUM))
        .padding(Padding::ZERO.left(10).top(28).bottom(18))
        .into()
}

fn favorites<'a>(app: &'a App, page: &'a CallsPage) -> Element<'a, Message> {
    let add = page::action_row(Icon::AddPerson, "Add favorite", Message::Calls(CallsMessage::Choose(PersonFor::Favorite)));
    let rows = page.favorites.iter().map(|favorite| favorite_row(app, favorite));

    column![section_title("Favorites"), add].extend(rows).into()
}

fn favorite_row<'a>(app: &'a App, favorite: &'a Contact) -> Element<'a, Message> {
    let line = page::wide_row(
        new_chat::contact_line(app, favorite),
        Message::Chat(ChatMessage::Open(favorite.id.clone())),
    );
    let call = app.can_call(&favorite.id).then(|| call_button(favorite.id.clone()));

    row![line].push(call).align_y(Center).into()
}

// by the name or the number behind it
fn is_wanted(call: &Call, wanted: &str) -> bool {
    let number = call.chat.strip_suffix("@s.whatsapp.net").map(format_phone);

    is_in_name(&call.name, wanted) || number.is_some_and(|number| is_in_name(&number, wanted))
}

fn call_row<'a>(app: &'a App, page: &CallsPage, group: &CallGroup<'a>) -> Element<'a, Message> {
    let call = group.calls[0];
    let is_open = page.opened.as_ref().is_some_and(|id| group.calls.iter().any(|call| call.id == *id));

    let name = app.shown_name(&call.chat, &call.name);
    let name = match group.calls.len() {
        1 => name.to_string(),
        count => format!("{name} ({count})"),
    };
    let date = text(time::list_label(call.started_at)).size(12).style(style::ink(|colors| colors.secondary));
    let first_line = row![ellipsis(name, 16.0, |colors| colors.text), date].spacing(8).align_y(Center);

    let color: Pick = if call.is_missed() { |colors| colors.danger } else { |colors| colors.secondary };
    let direction = text(direction_word(call)).size(14).style(style::ink(color));
    let second_line = row![icon(call_icon(call), 16.0, color), direction].spacing(4).height(20).align_y(Center);

    let content = row![
        avatar(app, &call.chat, &call.name, AVATAR_SIZE),
        column![first_line, second_line].spacing(3)
    ]
    .spacing(16)
    .align_y(Center);
    let line = sidebar::list_row(content, is_open, Message::Calls(CallsMessage::OpenCall(call.id.clone())));

    if page.selection.is_some() {
        let toggle = Message::Calls(CallsMessage::Toggle(call.id.clone()));

        return chat_selection::selectable(page.is_selected(group), line, toggle);
    }

    sidebar::with_arrow(line, Row::new(), Menu::Call(call.id.clone()))
}

fn direction_word(call: &Call) -> &'static str {
    match call.from_me {
        _ if call.is_missed() => "Missed",
        Some(true) => "Outgoing",
        Some(false) => "Incoming",
        // the phone did not say who began
        None => "Call",
    }
}

fn call_icon(call: &Call) -> Icon {
    match (call.is_video, call.from_me) {
        (false, Some(true)) => Icon::CallOut,
        (false, Some(false)) => Icon::CallIn,
        (true, Some(true)) => Icon::VideoOut,
        (true, Some(false)) => Icon::VideoIn,
        (false, None) if call.is_missed() => Icon::CallIn,
        (true, None) if call.is_missed() => Icon::VideoIn,
        (false, None) => Icon::Call,
        (true, None) => Icon::VideoFilled,
    }
}

// above the list
pub fn menu<'a>() -> Element<'a, Message> {
    popup::menu(vec![vec![
        Entry::new(Icon::Select, "Select calls", Message::Calls(CallsMessage::Select)),
        Entry::new(Icon::Delete, "Clear call log", Message::Calls(CallsMessage::AskClear)),
    ]])
}

// none when the call is gone
pub fn row_menu<'a>(app: &App, id: &str) -> Option<Element<'a, Message>> {
    let Some(SidePage::Calls(page)) = &app.side else {
        return None;
    };
    let group = page.group_of(id)?;
    let chat = &group.newest().chat;
    let mut entries = vec![Entry::new(Icon::Chat, "Message", Message::Chat(ChatMessage::Open(chat.clone())))];

    if app.can_call(chat) {
        entries.push(Entry::new(Icon::Call, "Voice call", Message::Call(CallMessage::Start(chat.clone()))));
    }

    let delete = Entry {
        is_dangerous: true,
        ..Entry::new(Icon::Delete, "Delete call", Message::Calls(CallsMessage::AskDelete(group.ids())))
    };

    Some(popup::menu(vec![entries, vec![delete]]))
}

pub fn delete_question<'a>(ids: &[String]) -> Element<'a, Message> {
    let words = match ids.len() {
        1 => String::from("Delete this call?"),
        count => format!("Delete {count} calls?"),
    };
    let delete = Message::Calls(CallsMessage::Delete(ids.to_vec()));

    question(words, "Delete", delete)
}

pub fn clear_question<'a>() -> Element<'a, Message> {
    question(String::from("Clear the call log?"), "Clear call log", Message::Calls(CallsMessage::Clear))
}

fn question<'a>(words: String, label: &'static str, message: Message) -> Element<'a, Message> {
    let choice = Choice { label, message, is_dangerous: true };

    dialog::question(words, "This removes them from this app only. Your phone keeps its own call log.", vec![choice])
}

fn call_button<'a>(chat: String) -> Element<'a, Message> {
    let call = button(icon(Icon::Call, 21.0, |colors| colors.text))
        .padding(9)
        .style(style::round_button)
        .on_press(Message::Call(CallMessage::Start(chat)));

    hinted_above(call, "Voice call")
}

// nothing rings before the button of someone is clicked
pub fn new_call_dialog<'a>(app: &'a App, chosen: &'a NewCallDialog) -> Element<'a, Message> {
    let title = match chosen.person_for {
        PersonFor::Call => "New call",
        PersonFor::Favorite => "Add favorite",
    };
    let title = text(title).size(19).font(style::MEDIUM);
    let field = search::field(
        FORWARD_SEARCH,
        "Search name or number",
        &chosen.search,
        Message::Focus(FORWARD_SEARCH),
        |text| Message::Calls(CallsMessage::SearchContact(text)),
    );

    let mut people = Column::new();
    let found = sections(&chosen.contacts, &chosen.search);

    if found.is_empty() {
        people = people.push(page::quiet_words("No contacts found"));
    }

    for contact in found.into_iter().flat_map(|(_, contacts)| contacts) {
        let id = contact.id.clone();
        let button = match chosen.person_for {
            PersonFor::Call => call_button(id),
            PersonFor::Favorite => {
                icon_button(Icon::Heart, "Add to Favorites", Message::ActOnChat(id, ChatAction::AddFavorite))
            }
        };
        let line = row![new_chat::contact_line(app, contact), button]
            .spacing(8)
            .align_y(Center);

        people = people.push(container(line).padding([7, 8]));
    }

    let people = scrollable(people)
        .direction(style::scrollbar_of(6.0))
        .width(Fill)
        .height(LIST_HEIGHT)
        .style(style::hidden_scrollbar);
    let cancel = container(dialog::cancel()).align_right(Fill);

    column![title, field, people, cancel].spacing(14).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::CallOutcome;

    #[test]
    fn a_call_is_found_by_its_number_too() {
        let call = Call {
            id: "A".into(),
            chat: "12025550143@s.whatsapp.net".into(),
            name: "Ana".into(),
            from_me: None,
            is_video: false,
            started_at: 1,
            outcome: CallOutcome::Missed,
            seconds: None,
            is_elsewhere: false,
        };

        for (wanted, is_found) in [("", true), ("an", true), ("+1 202", true), ("5550", true), ("bim", false), ("777", false)] {
            assert_eq!(is_wanted(&call, wanted), is_found, "{wanted}");
        }
        assert_eq!(direction_word(&call), "Missed");
    }
}
