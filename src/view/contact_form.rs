use iced::widget::{column, container, row, text, toggler};
use iced::{Center, Element, Fill};

use super::{page, style};
use crate::app::{ContactForm, ContactMessage, FIRST_NAME, Message};
use crate::whatsapp::read_number;

pub fn view(form: &ContactForm) -> Element<'_, Message> {
    let is_new = form.id.is_none();
    let title = if is_new { "New contact" } else { "Edit contact" };
    let save = Message::Contact(ContactMessage::Save);

    let first_name = page::form_field(
        "First name",
        Some(FIRST_NAME),
        &form.first_name,
        Some(|text| Message::Contact(ContactMessage::FirstName(text))),
        save.clone(),
    );
    let last_name = page::form_field(
        "Last name",
        None,
        &form.last_name,
        Some(|text| Message::Contact(ContactMessage::LastName(text))),
        save.clone(),
    );
    // the number is who it is, another one is another contact
    let type_number: fn(String) -> Message = |text| Message::Contact(ContactMessage::Number(text));
    let number = page::form_field(
        "Phone number with country code",
        None,
        &form.number,
        is_new.then_some(type_number),
        save.clone(),
    );

    let on_phone = toggler(form.is_on_phone)
        .size(20)
        .style(style::switch)
        .on_toggle(|is_on| Message::Contact(ContactMessage::OnPhone(is_on)));
    let on_phone = row![text("Save to the address book of the phone").size(14).width(Fill), on_phone]
        .spacing(12)
        .align_y(Center);

    let is_whole = !form.first_name.trim().is_empty() && read_number(&form.number).is_some();
    let label = if form.is_saving { "Saving" } else { "Save" };
    let fields = column![
        first_name,
        last_name,
        number,
        on_phone,
        page::main_button(label, (is_whole && !form.is_saving).then_some(save))
    ]
    .spacing(18);

    column![
        page::led_back_by(title, Message::LeaveSidePage),
        page::scrolled(container(fields).padding([10, 21]))
    ]
    .into()
}
