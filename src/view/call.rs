use iced::widget::{Row, button, column, container, opaque, row};
use iced::{Center, Element, Fill};

use super::avatar::avatar;
use super::ellipsis::ellipsis;
use super::hint::hinted;
use super::icon::{Icon, icon};
use super::photo::length_label;
use super::soft_shadow::lifted;
use super::style;
use crate::app::{App, Call, CallMessage, CallStage, Message};
use crate::whatsapp::CallProgress;

const WIDTH: f32 = 380.0;
const AVATAR_SIZE: f32 = 48.0;

// lies at the upper edge, and everything else can still be used
pub fn view<'a>(app: &'a App, call: &'a Call) -> Element<'a, Message> {
    let (id, name) = if app.lock.is_closed {
        ("", "Whatsup")
    } else {
        (call.chat.as_str(), call.name.as_str())
    };
    let names = column![
        ellipsis(name, 16.0, |colors| colors.text),
        ellipsis(describe(&call.stage), 13.0, |colors| colors.secondary),
    ]
    .spacing(2)
    .width(Fill);

    let line = row![avatar(app, id, name, AVATAR_SIZE), names, buttons(call)]
        .spacing(14)
        .align_y(Center);
    let card = container(line)
        .width(WIDTH)
        .padding(14)
        .style(style::popup(style::POPUP_RADIUS));

    container(opaque(lifted(card, style::POPUP_RADIUS)))
        .center_x(Fill)
        .padding(16)
        .into()
}

fn describe(stage: &CallStage) -> String {
    match stage {
        CallStage::Offered(_) => String::from("Incoming voice call"),
        CallStage::Waiting(CallProgress::Ringing) => String::from("Ringing…"),
        CallStage::Waiting(CallProgress::Calling) => String::from("Calling…"),
        CallStage::Waiting(_) => String::from("Connecting…"),
        CallStage::Talking(since) => length_label(since.elapsed().as_secs() as u32),
    }
}

fn buttons(call: &Call) -> Row<'_, Message> {
    let mut line = row![].spacing(8);

    match call.stage {
        CallStage::Offered(_) => {
            line = line.push(sign(Icon::Call, "Answer", style::accent_button, CallMessage::Answer));
        }
        CallStage::Talking(_) => {
            let (shape, label) = if call.is_muted {
                (Icon::MicrophoneOff, "Unmute")
            } else {
                (Icon::Microphone, "Mute")
            };
            let mute = button(icon(shape, 22.0, |colors| colors.text))
                .padding(9)
                .style(style::start_button)
                .on_press(Message::Call(CallMessage::ToggleMute));

            line = line.push(hinted(mute, label));
        }
        CallStage::Waiting(_) => {}
    }

    let label = if matches!(call.stage, CallStage::Offered(_)) {
        "Decline"
    } else {
        "Hang up"
    };

    line.push(sign(Icon::HangUp, label, style::danger_button, CallMessage::HangUp))
}

fn sign<'a>(
    shape: Icon,
    label: &'a str,
    look: fn(&iced::Theme, button::Status) -> button::Style,
    message: CallMessage,
) -> Element<'a, Message> {
    let sign = button(icon(shape, 22.0, |colors| colors.surface))
        .padding(9)
        .style(look)
        .on_press(Message::Call(message));

    hinted(sign, label)
}
