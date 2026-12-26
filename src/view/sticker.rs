use iced::widget::{Space, button, center, column, container, image, text};
use iced::{Center, Element};

use super::animation::animation;
use super::emoji::EMOJI;
use super::icon::{Icon, icon};
use super::over::over;
use super::presence::{Distance, presence};
use super::style;
use crate::app::{App, Message, Sticker, StickerMessage};
use crate::picture::Frame;
use crate::store;

const SIDE: f32 = 190.0;

pub fn view<'a>(app: &'a App, message: &'a store::Message) -> Element<'a, Message> {
    // there are no keys for it, so there is nothing to wait for
    if message.has_no_file() {
        return tile(sticker_icon());
    }

    let sticker = app.stickers.get(&message.id);

    let content: Element<'_, Message> = match sticker {
        None | Some(Sticker::Loading(None, _)) => tile(Space::new().into()),
        Some(Sticker::Loading(Some(frame), _) | Sticker::Paused(frame)) => still(frame),
        Some(Sticker::Playing(player)) => animation(player, SIDE, SIDE).into(),
        Some(Sticker::Lottie {
            picture: Some(frame),
            ..
        }) => still(frame),
        Some(Sticker::Lottie {
            picture: None,
            emoji,
        }) => match emoji {
            Some(emoji) => tile(text(emoji).font(EMOJI).size(64).into()),
            None => tile(sticker_icon()),
        },
        Some(Sticker::Failed) => button(tile(retry_sign()))
            .padding(0)
            .style(style::bare_button)
            .on_press_with(|| sticker_message(message, StickerMessage::Retry))
            .into(),
    };

    let is_stopped = matches!(sticker, None | Some(Sticker::Paused(_)));
    let is_active = matches!(sticker, Some(Sticker::Loading(..) | Sticker::Playing(_)));

    // nobody sees it play behind the viewer
    let is_covered = app.viewer.is_some();

    let visibility = presence(move |distance| match distance {
        Distance::Visible if is_covered && is_active => {
            Some(sticker_message(message, StickerMessage::Hide))
        }
        _ if is_covered => None,
        Distance::Visible if is_stopped => Some(sticker_message(message, StickerMessage::Show)),
        Distance::Close | Distance::Far if is_active => {
            Some(sticker_message(message, StickerMessage::Hide))
        }
        _ => None,
    });

    over(content, visibility).into()
}

fn sticker_message(message: &store::Message, action: StickerMessage) -> Message {
    Message::Sticker(message.id.clone(), action)
}

fn still(frame: &Frame) -> Element<'_, Message> {
    image(&frame.handle).width(SIDE).height(SIDE).into()
}

fn sticker_icon<'a>() -> Element<'a, Message> {
    icon(Icon::Sticker, 40.0, |colors| colors.secondary).into()
}

fn retry_sign<'a>() -> Element<'a, Message> {
    let label = text("Retry")
        .size(13)
        .style(style::ink(|colors| colors.secondary));

    column![icon(Icon::Save, 24.0, |colors| colors.secondary), label]
        .spacing(4)
        .align_x(Center)
        .into()
}

// a quiet place for a sticker that is not here
fn tile(sign: Element<'_, Message>) -> Element<'_, Message> {
    container(center(sign))
        .width(SIDE)
        .height(SIDE)
        .style(style::photo_box)
        .into()
}
