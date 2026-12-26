use iced::widget::{button, center, column, container, qr_code, text};
use iced::{Center, Element};

use super::style;
use crate::app::Message;
use crate::whatsapp::StopReason;

const QR_SIZE: f32 = 300.0;

pub fn waiting() -> Element<'static, Message> {
    center(text("Connecting to WhatsApp").style(style::ink(|colors| colors.secondary))).into()
}

pub fn qr(data: &qr_code::Data) -> Element<'_, Message> {
    let code = container(qr_code(data).total_size(QR_SIZE).style(style::qr_colors))
        .padding(12)
        .style(style::qr_frame);

    let steps = column![
        text("1. Open WhatsApp on your phone"),
        text("2. Go to Linked devices, then Link a device"),
        text("3. Point the phone at this code"),
    ]
    .spacing(6);

    let warning = text(
        "whatsup-rs is not made by WhatsApp and breaks its terms of service. \
         WhatsApp can ban accounts that use it, so link a number you can afford to lose.",
    )
    .size(13)
    .style(style::ink(|colors| colors.secondary))
    .width(420)
    .align_x(Center);

    let content = column![text("Link your phone").size(24), code, steps, warning]
        .spacing(24)
        .align_x(Center);

    center(content).into()
}

pub fn stopped(reason: StopReason) -> Element<'static, Message> {
    let (label, message) = match reason {
        StopReason::LinkingFailed | StopReason::LoggedOut => ("Link again", Message::LinkAgain),
        StopReason::CodeExpired => ("New code", Message::Restart),
        StopReason::OpenedElsewhere => ("Use here", Message::Restart),
        StopReason::Outdated | StopReason::Banned { .. } | StopReason::CouldNotStart => {
            ("Try again", Message::Restart)
        }
    };

    let next_step = button(label)
        .padding([10, 20])
        .style(style::accent_button)
        .on_press(message);

    let content = column![text(describe(reason)).size(18), next_step]
        .spacing(20)
        .align_x(Center);

    center(content).into()
}

fn describe(reason: StopReason) -> String {
    let sentence = match reason {
        StopReason::CodeExpired => "The QR code expired.",
        StopReason::LinkingFailed => "Your phone could not be linked.",
        StopReason::LoggedOut => "This device is no longer linked to your phone.",
        StopReason::OpenedElsewhere => "Your account is open in another window.",
        StopReason::Outdated => "WhatsApp needs a newer version of this app.",
        StopReason::Banned { hours } => {
            return format!("WhatsApp banned this account for about {hours} hours.");
        }
        StopReason::CouldNotStart => "Whatsup could not be started.",
    };

    String::from(sentence)
}
