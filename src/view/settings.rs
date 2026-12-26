use iced::theme::Mode;
use iced::widget::{Column, button, center_x, column, container, radio, row, text, toggler};
use iced::{Center, Element, Fill, Padding};

use super::avatar::avatar;
use super::ellipsis::ellipsis;
use super::icon::Icon;
use super::page::{self, SIDE, SIGN};
use super::lock::{password_field, problem};
use super::{profile, search, style};
use crate::app::{
    ALL_SHORTCUTS, App, ChatAction, LOCK_TIMES, LockForm, LockMessage, Message, NEW_PASSWORD, SETTINGS_SEARCH, Settings, SettingsMessage, SettingsPart, choose_theme,
};

const HELP: &str = "https://github.com/MystiaFin/whatsup-rs/issues";

pub fn view<'a>(app: &'a App, page: &'a Settings) -> Element<'a, Message> {
    let Some(part) = page.part else {
        return first_page(app, page);
    };

    let content = match part {
        SettingsPart::Profile => profile::view(app, &page.profile),
        SettingsPart::Privacy => blocked_people(app),
        SettingsPart::Lock => app_lock(app, &page.lock),
        SettingsPart::Chats => themes(app),
        SettingsPart::Notifications => notifications(app),
        SettingsPart::Shortcuts => shortcuts(),
    };

    column![
        page::led_back_by(title(part), Message::LeaveSidePage),
        page::scrolled(content)
    ]
    .into()
}

fn title(part: SettingsPart) -> &'static str {
    match part {
        SettingsPart::Profile => "Edit profile",
        SettingsPart::Privacy => "Privacy",
        SettingsPart::Lock => "App lock",
        SettingsPart::Chats => "Chats",
        SettingsPart::Notifications => "Notifications",
        SettingsPart::Shortcuts => "Keyboard shortcuts",
    }
}

fn first_page<'a>(app: &'a App, page: &'a Settings) -> Element<'a, Message> {
    let name = text(app.own_name()).size(22);
    let field = search::field(
        SETTINGS_SEARCH,
        "Search",
        &page.search,
        Message::Focus(SETTINGS_SEARCH),
        |text| Message::Settings(SettingsMessage::Search(text)),
    );
    let is_searched = !page.search.trim().is_empty();
    let picture = (!is_searched).then(|| container(center_x(profile::picture(app, &page.profile))).padding([24, 0]));

    let content = Column::new().push(picture).push(entries(&page.search));

    column![
        container(name).padding(Padding::from([18, 21])),
        container(field).padding([4, 18]),
        page::scrolled(container(content).padding([10, 10]))
    ]
    .into()
}

fn entries<'a>(searched: &str) -> Element<'a, Message> {
    let part = |icon, name, part, details| {
        let show = Message::Settings(SettingsMessage::Show(part));

        (icon, name, details, show)
    };
    let help = Message::OpenLink(String::from(HELP));
    let all = [
        part(Icon::Profile, "Profile", SettingsPart::Profile, "Name, profile picture, username"),
        part(Icon::Lock, "Privacy", SettingsPart::Privacy, "Blocked contacts"),
        part(Icon::Key, "App lock", SettingsPart::Lock, "Password for this window"),
        part(Icon::ChatsLine, "Chats", SettingsPart::Chats, "Theme"),
        part(Icon::Bell, "Notifications", SettingsPart::Notifications, "Messages, groups"),
        part(Icon::Keyboard, "Keyboard shortcuts", SettingsPart::Shortcuts, "Quick actions"),
        (Icon::Help, "Help and feedback", "Report a problem", help),
    ];
    let wanted = searched.trim().to_lowercase();
    let fits = |words: &str| words.to_lowercase().contains(&wanted);

    let mut list = Column::new();

    for (icon, name, details, message) in all {
        if fits(name) || fits(details) {
            list = list.push(page::detailed_row(icon, name, details, message));
        }
    }

    if fits("Log out") {
        list = list.push(page::red_row(Icon::Leave, "Log out", Message::AskLogOut));
    }

    list.into()
}

fn quiet<'a>(words: &'a str) -> Element<'a, Message> {
    text(words)
        .size(13)
        .style(style::ink(|colors| colors.secondary))
        .into()
}

fn blocked_people<'a>(app: &App) -> Element<'a, Message> {
    let people = app.blocked_people();

    if people.is_empty() {
        return page::quiet_words("No blocked contacts");
    }

    let mut list = column![quiet("Blocked contacts")].spacing(16);

    for (id, name) in people {
        let unblock = button(text("Unblock").size(14))
            .padding([8, 16])
            .style(style::outlined_button)
            .on_press(Message::ActOnChat(String::from(id), ChatAction::Unblock));
        let picture = avatar(app, id, &name, SIGN);
        let name = container(ellipsis(name, 15.0, |colors| colors.text)).width(Fill);

        list = list.push(row![picture, name, unblock].spacing(14).align_y(Center));
    }

    container(list).padding([10.0, SIDE]).into()
}

fn app_lock<'a>(app: &App, form: &'a LockForm) -> Element<'a, Message> {
    let content = if app.lock.is_on() {
        lock_choices(app, form)
    } else {
        new_password(form)
    };
    let limits = quiet(
        "App lock hides your chats in this window. It does not encrypt the files on this \
         computer, so someone who can open those can still read them.",
    );

    container(content.push(limits)).padding([10.0, SIDE]).into()
}

fn new_password(form: &LockForm) -> Column<'_, Message> {
    let first = password_field("New password", &form.first, LockMessage::TypeFirst, LockMessage::TurnOn)
        .id(NEW_PASSWORD);
    let second = password_field("The same again", &form.second, LockMessage::TypeSecond, LockMessage::TurnOn);
    let turn_on = (!form.is_checking).then_some(Message::Lock(LockMessage::TurnOn));

    column![
        quiet("Ask for a password when this window was not used for a while, and after each start."),
        first,
        second
    ]
    .push(form.problem.map(problem))
    .push(page::main_button("Turn on", turn_on))
    .spacing(12)
}

fn lock_choices<'a>(app: &App, form: &'a LockForm) -> Column<'a, Message> {
    let mut times = column![quiet("Lock when not in use")].spacing(18);

    for (name, seconds) in LOCK_TIMES {
        let choose = |seconds| Message::Lock(LockMessage::ChooseTime(seconds));

        times = times.push(choice(name, seconds, Some(app.lock.seconds), choose));
    }

    let password = password_field("Your password", &form.first, LockMessage::TypeFirst, LockMessage::TurnOff);
    let turn_off = button(text("Turn off").size(14))
        .padding([8, 16])
        .style(style::outlined_button)
        .on_press_maybe((!form.is_checking).then_some(Message::Lock(LockMessage::TurnOff)));

    column![
        times,
        page::main_button("Lock now", Some(Message::Lock(LockMessage::Close))),
        quiet("Turn off app lock"),
        password
    ]
    .push(form.problem.map(problem))
    .push(turn_off)
    .spacing(12)
}

fn choice<'a, Value: Copy + Eq>(
    name: &'a str,
    value: Value,
    chosen: Option<Value>,
    choose: impl FnOnce(Value) -> Message,
) -> Element<'a, Message> {
    radio(name, value, chosen, choose)
        .size(18)
        .spacing(14)
        .text_size(15)
        .style(style::choice)
        .into()
}

fn themes<'a>(app: &App) -> Element<'a, Message> {
    let themes = [
        ("System default", None),
        ("Light", Some(Mode::Light)),
        ("Dark", Some(Mode::Dark)),
    ];
    let mut list = column![quiet("Theme")].spacing(18);
    let chosen = themes.iter().position(|(_, theme)| *theme == app.chosen_theme());

    for (place, (name, theme)) in themes.into_iter().enumerate() {
        list = list.push(choice(name, place, chosen, |_| choose_theme(theme)));
    }

    container(list).padding([10.0, SIDE]).into()
}

fn notifications<'a>(app: &App) -> Element<'a, Message> {
    let switch = toggler(app.has_notifications)
        .size(20)
        .style(style::switch)
        .on_toggle(|is_on| Message::Settings(SettingsMessage::Notify(is_on)));
    let words = column![
        text("Show notifications").size(15),
        quiet("For new messages in chats and groups")
    ]
    .spacing(4)
    .width(Fill);

    container(row![words, switch].spacing(12).align_y(Center))
        .padding([10.0, SIDE])
        .into()
}

fn shortcuts<'a>() -> Element<'a, Message> {
    let mut list = Column::new().spacing(20);

    for shortcut in ALL_SHORTCUTS {
        let keys = text(shortcut.label())
            .size(13)
            .style(style::ink(|colors| colors.secondary));

        list = list.push(row![text(shortcut.name()).size(15).width(Fill), keys].align_y(Center));
    }

    container(list).padding([10.0, SIDE]).into()
}
