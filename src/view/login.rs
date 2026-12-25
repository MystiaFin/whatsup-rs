use iced::widget::{button, center, column, container, qr_code, text};
use iced::{Center, Element};

use super::style;
use crate::app::Message;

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
        "wa-iced is not made by WhatsApp and breaks its terms of service. \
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

pub fn stopped(reason: &str) -> Element<'_, Message> {
    let link_again = button("Link again")
        .padding([10, 20])
        .style(style::accent_button)
        .on_press(Message::LinkAgain);

    let hint = text("Linking again removes the chats stored on this computer.")
        .size(13)
        .style(style::ink(|colors| colors.secondary));

    let content = column![text(reason).size(18), link_again, hint]
        .spacing(20)
        .align_x(Center);

    center(content).into()
}
