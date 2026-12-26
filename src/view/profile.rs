use iced::widget::{Column, button, center_x, column, container, image, row, text};
use iced::{Center, Element, Fill};

use super::avatar::avatar;
use super::hint::{hinted, icon_button};
use super::hover::on_hover;
use super::icon::{Icon, icon};
use super::over::over;
use super::{page, style};
use crate::app::{App, Message, PROFILE_FIELD, Profile, ProfileField, ProfileMessage};

pub const PICTURE_SIZE: f32 = 120.0;
const SIDE: f32 = 30.0;
const LINE_HEIGHT: f32 = 34.0;
// stands there while i have not written anything
const NO_ABOUT: &str = "Current mood";

pub fn view<'a>(app: &'a App, profile: &'a Profile) -> Element<'a, Message> {
    let about = profile.about.as_deref().unwrap_or(NO_ABOUT);
    let smile = icon(Icon::Smile, 22.0, |colors| colors.accent);
    let about = row![smile, text(about).size(16)].spacing(10).align_y(Center);
    let name = text(app.own_name()).size(16);

    let mut parts = column![
        part("About", editable(profile, ProfileField::About, "About", about)),
        part("Name", editable(profile, ProfileField::Name, "Your name", name)),
    ]
    .spacing(48);

    if let Some(username) = &profile.username {
        let label = if username.is_reserved { "Reserved Username" } else { "Username" };

        parts = parts.push(part(label, fact(Icon::At, username.name.clone())));
    }

    if let Some(number) = app.own_number() {
        let copy = icon_button(Icon::Copy, "Copy", Message::Profile(ProfileMessage::CopyNumber));
        let line = row![container(fact(Icon::Call, number)).width(Fill), copy].align_y(Center);

        parts = parts.push(part("Phone", line));
    }

    column![
        container(changeable_picture(app, profile)).padding([24, 0]),
        container(parts).padding([24.0, SIDE])
    ]
    .into()
}

pub fn picture<'a>(app: &App, profile: &Profile) -> Element<'a, Message> {
    match (&profile.picture, &app.own_id) {
        (Some(picture), _) => image(picture).width(PICTURE_SIZE).height(PICTURE_SIZE).into(),
        (None, Some(id)) => avatar(app, id, "You", PICTURE_SIZE),
        (None, None) => Column::new().into(),
    }
}

fn changeable_picture<'a>(app: &App, profile: &Profile) -> Element<'a, Message> {
    let choose = button(picture(app, profile))
        .padding(0)
        .style(style::bare_button)
        .on_press(Message::Profile(ProfileMessage::ChoosePicture));
    let camera = container(icon(Icon::Camera, 48.0, style::photo_text))
        .center(PICTURE_SIZE)
        .style(style::picture_shade);

    center_x(hinted(over(choose, on_hover(camera)), "Edit")).into()
}

fn part<'a>(label: &'a str, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let label = text(label)
        .size(13.5)
        .font(style::MEDIUM)
        .style(style::ink(|colors| colors.secondary));

    column![label, container(content)]
        .spacing(16)
        .into()
}

fn fact<'a>(shape: Icon, value: String) -> Element<'a, Message> {
    row![icon(shape, 22.0, |colors| colors.secondary), text(value).size(16)]
        .spacing(24)
        .height(LINE_HEIGHT)
        .align_y(Center)
        .into()
}

fn editable<'a>(
    profile: &'a Profile,
    field: ProfileField,
    hint: &'static str,
    shown: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    if let Some(edit) = profile.edit.as_ref().filter(|edit| edit.field == field) {
        return page::edit_line(
            PROFILE_FIELD,
            hint,
            &edit.text,
            |text| Message::Profile(ProfileMessage::Type(text)),
            Message::Profile(ProfileMessage::Save),
            Message::Profile(ProfileMessage::StopEditing),
        );
    }

    let edit = icon_button(Icon::Edit, "Edit", Message::Profile(ProfileMessage::Edit(field)));

    row![container(shown).width(Fill), edit].align_y(Center).into()
}
