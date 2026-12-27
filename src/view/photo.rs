use iced::widget::{Space, button, center, container, image, row, stack, text};
use iced::{Center, Element};

use super::animation::animation;
use super::icon::{Icon, icon};
use super::over::over;
use super::presence::{Distance, presence};
use super::spinner::spinner;
use super::style;
use crate::app::{Message, Photo, PhotoMessage, PhotoState, ViewerMessage};
use crate::picture::fit_photo;
use crate::store::{self, Kind};

const LARGEST: f32 = 330.0;

// how far the file of a message is
pub enum Download {
    Loading,
    Ready,
    // waits for a click, with its size in bytes
    Offered(u64),
    Failed,
    // there are no keys for it, so there is nothing to wait for
    Gone,
}

impl Download {
    pub fn of(message: &store::Message, photo: Option<&Photo>) -> Self {
        if message.has_no_file() {
            return Download::Gone;
        }

        match photo.map(|photo| &photo.state) {
            None | Some(PhotoState::Loading(_)) => Download::Loading,
            Some(PhotoState::Ready) => Download::Ready,
            Some(PhotoState::TooBig(size)) => Download::Offered(*size),
            Some(PhotoState::Failed) => Download::Failed,
        }
    }

    // what a click on it does
    pub fn on_press(&self, message: &store::Message) -> Option<Message> {
        let id = message.id.clone();

        match self {
            Download::Loading | Download::Ready if message.kind.is_picture() => {
                Some(Message::Viewer(ViewerMessage::Open(id)))
            }
            Download::Ready => Some(Message::OpenFile(id)),
            Download::Offered(_) | Download::Failed => {
                Some(Message::Photo(id, PhotoMessage::Load))
            }
            Download::Loading | Download::Gone => None,
        }
    }
}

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

// a photo, or the still picture of a video
pub fn view<'a>(message: &'a store::Message, photo: Option<&'a Photo>) -> Element<'a, Message> {
    let (width, height) = size_of(message, photo);
    let download = Download::of(message, photo);

    if matches!(download, Download::Gone) {
        return lost_sign(message, width, height);
    }

    let motion = photo.and_then(|photo| photo.motion.as_ref());
    let picture: Element<'_, Message> = match photo.and_then(|photo| photo.picture.as_ref()) {
        _ if let Some(player) = motion => animation(player, width, height).into(),
        Some(picture) => image(&picture.handle).width(width).height(height).into(),
        None => container(Space::new().width(width).height(height))
            .style(style::photo_box)
            .into(),
    };

    let on_press = download.on_press(message);
    let offer = match &download {
        Download::Offered(size) => Some(size_label(*size)),
        Download::Failed => Some(String::from("Retry")),
        _ => None,
    };

    let picture: Element<'_, Message> = match (offer, on_press) {
        (Some(label), Some(load)) => stack![picture, center(load_button(label, load))].into(),
        (_, on_press) => button(picture)
            .padding(0)
            .style(style::bare_button)
            .on_press_maybe(on_press)
            .into(),
    };

    let sign = state_sign(message, photo, &download);
    let mark: Element<'_, Message> = match video_label(message.kind, message.facts.seconds) {
        Some(label) => container(video_mark(label))
            .height(height)
            .align_bottom(height)
            .padding(6)
            .into(),
        None => Space::new().into(),
    };
    let picture = stack![picture, sign, mark];

    over(picture, follow_scrolling(message, photo)).into()
}

fn lost_sign<'a>(message: &store::Message, width: f32, height: f32) -> Element<'a, Message> {
    let shape = if message.kind.is_video() {
        Icon::Video
    } else {
        Icon::Photo
    };
    let sign = icon(shape, 40.0, |colors| colors.secondary);

    container(center(sign))
        .width(width)
        .height(height)
        .style(style::photo_box)
        .into()
}

// turning while it loads, a triangle on a video that can play
fn state_sign<'a>(
    message: &store::Message,
    photo: Option<&Photo>,
    download: &Download,
) -> Element<'a, Message> {
    // it goes away without a trace once the photo is there
    let is_loading = matches!(
        photo.map(|photo| &photo.state),
        Some(PhotoState::Loading(_))
    );
    let is_playable = matches!(download, Download::Ready)
        && matches!(message.kind, Kind::Video | Kind::VideoNote);

    if is_loading {
        center(spinner(32.0, style::photo_text)).into()
    } else if is_playable {
        center(play_sign()).into()
    } else {
        Space::new().into()
    }
}

pub fn play_sign<'a>() -> Element<'a, Message> {
    container(icon(Icon::Play, 30.0, style::photo_text))
        .center(52)
        .style(style::play_sign)
        .into()
}

// none for a photo
pub fn video_label(kind: Kind, seconds: Option<u32>) -> Option<String> {
    match kind {
        Kind::Gif => Some(String::from("GIF")),
        Kind::Video | Kind::VideoNote => {
            Some(seconds.map(length_label).unwrap_or_default())
        }
        _ => None,
    }
}

pub fn video_mark<'a>(label: String) -> Element<'a, Message> {
    let mut content = row![].spacing(4).align_y(Center);

    if label != "GIF" {
        content = content.push(icon(Icon::VideoFilled, 16.0, style::photo_text));
    }

    if !label.is_empty() {
        content = content.push(text(label).size(12));
    }

    container(content)
        .padding([2, 7])
        .style(style::photo_mark)
        .into()
}

// loads a file that comes on screen, and lets go of it when it is far away
pub fn follow_scrolling<'a>(
    message: &'a store::Message,
    photo: Option<&Photo>,
) -> Element<'a, Message> {
    if message.has_no_file() {
        return Space::new().into();
    }

    let is_known = photo.is_some();
    let can_come_back = matches!(
        photo.map(|photo| &photo.state),
        Some(PhotoState::Loading(_) | PhotoState::Ready)
    );

    presence(move |distance| {
        let step = match distance {
            // a failed one stays, otherwise it would be asked for on every way past it
            Distance::Far if can_come_back => PhotoMessage::Hide,
            Distance::Visible | Distance::Close if !is_known => PhotoMessage::Show,
            _ => return None,
        };

        Some(Message::Photo(message.id.clone(), step))
    })
    .into()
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

// like "1:05"
pub fn length_label(seconds: u32) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);

    if hours > 0 {
        return format!("{hours}:{minutes:02}:{seconds:02}");
    }

    format!("{minutes}:{seconds:02}")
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

    #[test]
    fn lengths_are_short() {
        assert_eq!(length_label(5), "0:05");
        assert_eq!(length_label(65), "1:05");
        assert_eq!(length_label(3725), "1:02:05");
    }
}
