use iced::widget::{Space, button, center, column, container, image, text};
use iced::{Center, Element};

use super::animation::animation;
use super::icon::{Icon, icon};
use super::over::over;
use super::presence::{Distance, presence};
use super::style;
use crate::app::{App, Message, Sticker};
use crate::picture::Frame;
use crate::store::{self, Kind};

const SIDE: f32 = 190.0;

pub fn view<'a>(app: &'a App, message: &'a store::Message) -> Element<'a, Message> {
    let is_lost = message.kind == Kind::Sticker && !message.has_media && message.media_path.is_none();

    // older versions of the app did not save what is needed to download it
    if is_lost {
        return tile(if app.is_asking_phone() {
            "Asking your phone for this sticker"
        } else {
            "This sticker is only on your phone"
        });
    }

    let sticker = app.stickers.get(&message.id);

    let content: Element<'_, Message> = match sticker {
        None | Some(Sticker::Loading(None, _)) => Space::new().width(SIDE).height(SIDE).into(),
        Some(Sticker::Loading(Some(frame), _) | Sticker::Paused(frame)) => still(frame),
        Some(Sticker::Playing(player)) => animation(player, SIDE).into(),
        Some(Sticker::Lottie {
            picture: Some(frame),
            ..
        }) => still(frame),
        Some(Sticker::Lottie {
            picture: None,
            emoji,
        }) => lottie_tile(emoji.as_deref()),
        Some(Sticker::Failed) => button(tile("Sticker not loaded, click to try again"))
            .padding(0)
            .style(style::bare_button)
            .on_press_with(|| Message::RetrySticker(message.id.clone()))
            .into(),
    };

    let is_stopped = matches!(sticker, None | Some(Sticker::Paused(_)));
    let is_active = matches!(sticker, Some(Sticker::Loading(..) | Sticker::Playing(_)));

    let visibility = presence(move |distance| match distance {
        Distance::Visible if is_stopped => Some(Message::ShowSticker(message.id.clone())),
        Distance::Close | Distance::Far if is_active => Some(Message::HideSticker(message.id.clone())),
        _ => None,
    });

    over(content, visibility).into()
}

fn still(frame: &Frame) -> Element<'_, Message> {
    image(&frame.handle).width(SIDE).height(SIDE).into()
}

fn lottie_tile(emoji: Option<&str>) -> Element<'_, Message> {
    let picture: Element<'_, Message> = match emoji {
        Some(emoji) => text(emoji).size(56).into(),
        None => sticker_icon(),
    };

    tile_with(picture, "Animated sticker, open it on your phone")
}

fn tile(label: &str) -> Element<'_, Message> {
    tile_with(sticker_icon(), label)
}

fn sticker_icon<'a>() -> Element<'a, Message> {
    icon(Icon::Sticker, 40.0, |colors| colors.secondary).into()
}

fn tile_with<'a>(picture: Element<'a, Message>, label: &'a str) -> Element<'a, Message> {
    let label = text(label)
        .size(13)
        .style(style::ink(|colors| colors.secondary))
        .align_x(Center);

    let content = column![picture, label].spacing(8).align_x(Center);

    container(center(content).padding(16))
        .width(SIDE)
        .height(SIDE)
        .style(style::bubble(false, false))
        .into()
}
