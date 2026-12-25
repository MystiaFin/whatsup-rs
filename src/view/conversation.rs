use iced::keyboard::{Key, key};
use iced::widget::text_editor::{Binding, KeyPress, Status as EditorStatus};
use iced::widget::{
    Space, button, center, column, container, keyed_column, row, scrollable, stack, text, text_editor,
};
use iced::{Alignment, Center, Element, Fill, Padding, padding};

use super::avatar::avatar;
use super::ellipsis::ellipsis;
use super::icon::{Icon, icon};
use super::wallpaper::wallpaper;
use super::{bubble, style, time};
use crate::app::{
    App, COMPOSER, FOUND_MESSAGE, MESSAGE_LIST, Message, OpenChat, is_chat_search,
};
use crate::store::Kind;

const HEADER_HEIGHT: f32 = 64.0;
const AVATAR_SIZE: f32 = 40.0;
const RUN_GAP: f32 = 12.0;
const BUBBLE_GAP: f32 = 2.0 - bubble::SHADOW;

pub fn view(app: &App) -> Element<'_, Message> {
    let Some(chat) = &app.open_chat else {
        let hint = text("Pick a chat").style(style::ink(|colors| colors.secondary));

        return container(center(hint))
            .style(style::fill(|colors| colors.chat))
            .into();
    };

    let mut messages = stack![container(message_list(app, chat)).align_bottom(Fill)];

    if !chat.sees_newest {
        messages = messages.push(newest_button());
    }

    let background: Element<'_, Message> = match &app.wallpaper {
        Some(pattern) => wallpaper(pattern).into(),
        None => container(Space::new().width(Fill).height(Fill))
            .style(style::fill(|colors| colors.chat))
            .into(),
    };
    let body = stack![background, column![messages, composer(app)]];

    column![header(app, chat), body].into()
}

fn header<'a>(app: &'a App, chat: &'a OpenChat) -> Element<'a, Message> {
    let name = ellipsis(chat.name.as_str(), 16.0, |colors| colors.text);

    let search = button(icon(Icon::Search, 24.0, |colors| colors.text))
        .padding(8)
        .style(style::round_button)
        .on_press(Message::ShowChatSearch);

    let line = row![avatar(app, &chat.id, &chat.name, AVATAR_SIZE), name, search]
        .spacing(14)
        .align_y(Center);

    container(line)
        .height(HEADER_HEIGHT)
        .padding([0, 16])
        .align_y(Center)
        .into()
}

fn message_list<'a>(app: &'a App, chat: &'a OpenChat) -> Element<'a, Message> {
    let mut items: Vec<(i64, Element<'a, Message>)> = Vec::new();

    if chat.has_older {
        let load_older = button(text("Load older messages").size(13))
            .style(style::plain_button)
            .on_press(Message::LoadOlder);

        items.push((i64::MIN, container(load_older).center_x(Fill).into()));
    }

    let today = time::today();
    let mut previous = None;
    let mut last_day = None;

    for message in &chat.messages {
        let day = time::day_of(message.sent_at);
        let is_new_day = last_day != Some(day);

        if is_new_day {
            // rows count up from 1, so days get the numbers below
            let key = -i64::from(day.to_epoch_days());

            items.push((key, date_chip(time::day_label(day, today))));
            last_day = Some(day);
        }

        let is_first = bubble::starts_run(previous, message);
        let is_sticker = matches!(message.kind, Kind::Sticker | Kind::LottieSticker);
        let gap = if is_first && !is_new_day || is_sticker {
            RUN_GAP
        } else {
            BUBBLE_GAP
        };
        let bubble = bubble::view(app, message, chat.is_group, is_first);

        let mut row = container(bubble).padding(padding::top(gap));

        if app.found.as_deref() == Some(message.id.as_str()) {
            row = row.id(FOUND_MESSAGE).style(style::found);
        }

        items.push((message.row, row.into()));
        previous = Some(message);
    }

    if chat.until.is_some() {
        let load_newer = button(text("Load newer messages").size(13))
            .style(style::plain_button)
            .on_press(Message::LoadNewer);

        items.push((i64::MAX, container(load_newer).center_x(Fill).into()));
    }

    // when the list changes, iced can hand the state of one item to another without
    // looking whether it fits, and panics. a column has none itself and checks what is in it
    let items = items
        .into_iter()
        .map(|(key, item)| (key, column![item].width(Fill).into()));

    // the key keeps the state of a message with it when older ones load above
    let list = keyed_column(items)
        .width(Fill)
        .padding(Padding::ZERO.top(8).bottom(8));

    scrollable(list)
        .id(MESSAGE_LIST)
        .direction(style::scrollbar_of(2.0))
        .anchor_bottom()
        .on_scroll(|viewport| Message::Scrolled(viewport.absolute_offset().y))
        .width(Fill)
        .style(style::scrollbar)
        .into()
}

fn newest_button() -> Element<'static, Message> {
    let button = button(icon(Icon::Down, 24.0, |colors| colors.secondary))
        .padding(8)
        .style(style::floating_button)
        .on_press(Message::ShowNewest);

    container(button)
        .align_right(Fill)
        .align_bottom(Fill)
        .padding(16)
        .into()
}

fn date_chip(label: String) -> Element<'static, Message> {
    let chip = container(text(label).size(12.5).font(style::MEDIUM))
        .padding([4, 12])
        .style(style::date_chip);

    container(bubble::with_shadow(chip))
        .center_x(Fill)
        .padding([12, 0])
        .into()
}

fn composer(app: &App) -> Element<'_, Message> {
    let Some(draft) = app.draft() else {
        return column![].into();
    };

    let online = app.is_online();
    let has_text = !draft.text().trim().is_empty();

    let attach = button(icon(Icon::Clip, 24.0, |colors| colors.text))
        .padding(8)
        .style(style::round_button)
        .on_press_maybe(online.then_some(Message::PickImage));

    let input = text_editor(draft)
        .id(COMPOSER)
        .placeholder("Type a message")
        .on_action(Message::Edit)
        .key_binding(send_on_enter)
        .padding([10, 4])
        .size(15)
        .min_height(20)
        .max_height(160)
        .style(style::composer_input);

    let mut line = row![attach, input].spacing(4).align_y(Alignment::End);

    if has_text {
        let send = button(icon(Icon::Send, 20.0, |colors| colors.on_accent))
            .padding(8)
            .style(style::accent_button)
            .on_press_maybe(online.then_some(Message::Send));

        line = line.push(container(send).padding([2, 0]));
    }

    let pill = container(line)
        .padding(Padding::new(6.0).left(8).right(10))
        .style(style::composer);

    container(pill)
        .padding(Padding::new(12.0).top(4))
        .into()
}

/// Enter sends, shift+enter starts a new line.
fn send_on_enter(press: KeyPress) -> Option<Binding<Message>> {
    let is_focused = matches!(press.status, EditorStatus::Focused { .. });
    let is_enter = press.key == Key::Named(key::Named::Enter);

    if is_focused && is_enter && !press.modifiers.shift() {
        return Some(Binding::Custom(Message::Send));
    }

    // not a letter for the message
    if is_chat_search(&press.key, press.physical_key, press.modifiers) {
        return None;
    }

    Binding::from_key_press(press)
}
