use iced::widget::{Space, button, center, container, image, row, stack, text};
use iced::{Center, Element};

use super::icon::{Icon, icon};
use super::over::over;
use super::presence::{Distance, presence};
use super::spinner::spinner;
use super::style;
use crate::app::{Message, Photo, PhotoMessage, PhotoState, ViewerMessage};
use crate::picture::fit_photo;
use crate::store;

const LARGEST: f32 = 330.0;

// known before the photo is here, so nothing moves later
pub fn size_of(message: &store::Message, photo: Option<&Photo>) -> (f32, f32) {
    if let Some(size) = message.media_size {
        return fit_photo(size);
    }

    match photo.and_then(|photo| photo.picture.as_ref()) {
        Some(picture) => (picture.width, picture.height),
        None => (LARGEST, LARGEST / 2.0),
    }
}

pub fn view<'a>(message: &'a store::Message, photo: Option<&'a Photo>) -> Element<'a, Message> {
    let (width, height) = size_of(message, photo);

    // there are no keys for it, so there is nothing to wait for
    if message.has_no_file() {
        let sign = icon(Icon::Photo, 40.0, |colors| colors.secondary);

        return container(center(sign))
            .width(width)
            .height(height)
            .style(style::photo_box)
            .into();
    }

    let picture: Element<'_, Message> = match photo.and_then(|photo| photo.picture.as_ref()) {
        Some(picture) => image(&picture.handle).width(width).height(height).into(),
        None => container(Space::new().width(width).height(height))
            .style(style::photo_box)
            .into(),
    };

    let offer = match photo.map(|photo| &photo.state) {
        Some(PhotoState::TooBig(size)) => Some(size_label(*size)),
        Some(PhotoState::Failed) => Some(String::from("Retry")),
        _ => None,
    };

    let picture: Element<'_, Message> = match offer {
        Some(label) => {
            let load = Message::Photo(message.id.clone(), PhotoMessage::Load);

            stack![picture, center(load_button(label, load))].into()
        }
        None => button(picture)
            .padding(0)
            .style(style::bare_button)
            .on_press_with(|| Message::Viewer(ViewerMessage::Open(message.id.clone())))
            .into(),
    };

    // it goes away without a trace once the photo is there
    let is_loading = matches!(
        photo.map(|photo| &photo.state),
        Some(PhotoState::Loading(_))
    );
    let sign: Element<'_, Message> = if is_loading {
        center(spinner(32.0, style::photo_text)).into()
    } else {
        Space::new().into()
    };
    let picture = stack![picture, sign];

    let is_known = photo.is_some();
    let can_come_back = matches!(
        photo.map(|photo| &photo.state),
        Some(PhotoState::Loading(_) | PhotoState::Ready)
    );

    let visibility = presence(move |distance| {
        let step = match distance {
            // a failed one stays, otherwise it would be asked for on every way past it
            Distance::Far if can_come_back => PhotoMessage::Hide,
            Distance::Visible | Distance::Close if !is_known => PhotoMessage::Show,
            _ => return None,
        };

        Some(Message::Photo(message.id.clone(), step))
    });

    over(picture, visibility).into()
}

// after a failure, or for one that is too big to come by itself
pub fn load_button<'a>(label: String, load: Message) -> Element<'a, Message> {
    let label = text(label).size(13).font(style::MEDIUM);
    let content = row![icon(Icon::Save, 20.0, style::photo_text), label]
        .spacing(6)
        .align_y(Center);

    button(content)
        .padding([8, 14])
        .style(style::photo_button)
        .on_press(load)
        .into()
}

pub fn size_label(bytes: u64) -> String {
    const KILOBYTE: f64 = 1024.0;

    let kilobytes = bytes as f64 / KILOBYTE;

    if kilobytes < KILOBYTE {
        return format!("{} kB", kilobytes.ceil());
    }

    format!("{:.1} MB", kilobytes / KILOBYTE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_short() {
        assert_eq!(size_label(1), "1 kB");
        assert_eq!(size_label(500 * 1024), "500 kB");
        assert_eq!(size_label(12_900_000), "12.3 MB");
    }
}
