mod animation;
mod avatar;
mod bubble;
mod call;
mod calls;
mod chat_menu;
mod chat_selection;
mod click;
mod contact_form;
mod conversation;
mod dialog;
mod ellipsis;
mod emoji;
mod emoji_picker;
mod events;
mod file;
mod forward;
mod hint;
mod hover;
mod hover_bar;
mod icon;
mod info;
mod layer;
mod list_item;
mod lock;
mod login;
mod message_info;
mod message_menu;
mod nav;
mod new_chat;
mod new_group;
mod over;
mod page;
mod photo;
mod pictures;
mod pinned;
mod pop_out;
mod popup;
mod presence;
#[cfg(test)]
mod preview;
mod quote;
mod recording;
mod scroll_area;
mod search;
mod seek_bar;
mod selection;
mod profile;
mod settings;
mod side;
mod sidebar;
mod sound;
mod soft_shadow;
mod spinner;
mod start;
mod sticker;
mod stretched;
pub mod style;
pub mod time;
mod timer_choice;
mod toast;
mod viewer;
pub mod wallpaper;

use iced::widget::{Space, center, container, row, stack, text};
use iced::{Element, Fill};

use crate::app::{App, Dialog, Layer, Message, Panel, Screen, SidePage, read_event};
use events::with_events;
use over::over;
use soft_shadow::lifted;
use style::Pick;

const SMALLEST_CHAT: f32 = 360.0;
const PANEL_WIDTH: f32 = 380.0;

// The window itself has the colour of a surface. Another fill on top of it is paid for again
// with every small part that is redrawn.
pub fn view(app: &App) -> Element<'_, Message> {
    let screen = match &app.screen {
        Screen::Waiting => login::waiting(),
        Screen::QrCode(data) => login::qr(data),
        Screen::Stopped(reason) => login::stopped(*reason),
        Screen::Chats if app.lock.is_closed => return locked(app),
        Screen::Chats => chats(app),
    };

    let viewer = match &app.viewer {
        Some(viewer) => viewer::view(app, viewer),
        None => Space::new().into(),
    };
    let mut layers = stack![over(screen, viewer).hide_base(app.viewer.is_some())];

    if let Some(layer) = &app.layer {
        layers = layers.push(layer::view(app, layer));
    }

    if app.files_are_hovered && app.open_chat.is_some() {
        layers = layers.push(drop_cover());
    }

    if let Some(call) = &app.call {
        layers = layers.push(call::view(app, call));
    }

    if let Some(toast) = &app.toast {
        layers = layers.push(toast::view(toast));
    }

    with_events(layers, read_event).into()
}

// nothing that says who writes what
fn locked(app: &App) -> Element<'_, Message> {
    let mut layers = stack![lock::view(&app.lock)];

    if let Some(layer @ Layer::Dialog(Dialog::LogOut)) = &app.layer {
        layers = layers.push(layer::view(app, layer));
    }

    if let Some(call) = &app.call {
        layers = layers.push(call::view(app, call));
    }

    with_events(layers, read_event).into()
}

fn drop_cover() -> Element<'static, Message> {
    let words = text("Drop pictures here").size(22).font(style::MEDIUM);
    let words = container(words).padding([24, 40]).style(style::popup(style::POPUP_RADIUS));

    container(center(lifted(words, style::POPUP_RADIUS))).style(style::dimmed).into()
}

fn chats(app: &App) -> Element<'_, Message> {
    let screen = row![
        nav::view(app),
        vertical_line(|colors| colors.rail_line),
        sidebar::view(app),
        vertical_line(|colors| colors.list_line),
    ];

    if let Some(SidePage::Calls(page)) = &app.side {
        return screen.push(calls::beside_list(app, page)).into();
    }

    if let (Some(chat), Some(page)) = (&app.open_chat, app.picture_page()) {
        return screen.push(pictures::page(chat, page)).into();
    }

    let (Some(chat), Some(panel)) = (&app.open_chat, &app.panel) else {
        return screen.push(conversation::view(app)).into();
    };

    let panel = container(match panel {
        Panel::Search(search) => search::panel(chat, search),
        Panel::Info(info) => info::panel(app, info),
        Panel::MessageInfo { receivers, .. } => {
            message_info::panel(app, receivers, chat.is_group)
        }
    });

    if panel_covers_chat(app) {
        return screen.push(panel.width(Fill)).into();
    }

    screen
        .push(container(conversation::view(app)).width(Fill))
        .push(vertical_line(|colors| colors.list_line))
        .push(panel.width(PANEL_WIDTH))
        .into()
}

// A small window has no room for the panel next to the chat.
pub fn panel_covers_chat(app: &App) -> bool {
    room_beside_list(app) - PANEL_WIDTH < SMALLEST_CHAT
}

fn chat_width(app: &App) -> f32 {
    if app.panel.is_some() && !panel_covers_chat(app) {
        room_beside_list(app) - PANEL_WIDTH
    } else {
        room_beside_list(app)
    }
}

fn room_beside_list(app: &App) -> f32 {
    app.window_width - nav::WIDTH - sidebar::width(app)
}

fn vertical_line(pick: Pick) -> Element<'static, Message> {
    container(Space::new().width(1).height(Fill))
        .style(style::fill(pick))
        .into()
}
