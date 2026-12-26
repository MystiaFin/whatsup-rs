use iced::widget::{Space, button, center, column, container, row};
use iced::{Center, Element, Fill};

use super::ellipsis::ellipsis;
use super::icon::{Icon, icon};
use super::over::over;
use super::photo::{Download, follow_scrolling, length_label, size_label};
use super::spinner::spinner;
use super::style;
use crate::app::{Message, Photo, title};
use crate::store::{self, FileFacts, Kind};

pub const WIDTH: f32 = 330.0;
const SIGN_SIZE: f32 = 40.0;

// a sound or a document, with what is known about it
pub fn view<'a>(message: &'a store::Message, file: Option<&'a Photo>) -> Element<'a, Message> {
    let download = Download::of(message, file);

    let shape = match message.kind {
        // only when the file is lost, the others play in their bubble
        Kind::Voice => Icon::Microphone,
        Kind::Audio => Icon::Sound,
        _ => Icon::Document,
    };
    let sign = container(icon(shape, 24.0, |colors| colors.secondary)).center(SIGN_SIZE);

    let details = if message.has_no_file() {
        String::from("Open it on your phone")
    } else {
        file_details(&message.facts)
    };

    let name = ellipsis(title(message), 14.2, |colors| colors.text);
    let details = ellipsis(details, 12.0, |colors| colors.secondary);

    // a file that is here needs no sign
    let state: Element<'_, Message> = match download {
        Download::Loading => center(spinner(20.0, |colors| colors.secondary)).into(),
        Download::Offered(_) | Download::Failed => {
            center(icon(Icon::Save, 24.0, |colors| colors.secondary)).into()
        }
        Download::Ready | Download::Gone => Space::new().into(),
    };
    let state = container(state).width(SIGN_SIZE).height(SIGN_SIZE);

    let content = row![sign, column![name, details].spacing(3).width(Fill), state]
        .spacing(6)
        .align_y(Center);

    let tile = button(content)
        .width(WIDTH)
        .padding([8, 6])
        .style(style::bare_button)
        .on_press_maybe(download.on_press(message));
    let tile = container(tile).style(style::quote_box);

    over(tile, follow_scrolling(message, file)).into()
}

// like "PDF · 12 pages · 1.2 MB"
pub fn file_details(facts: &FileFacts) -> String {
    let mut parts = Vec::new();

    if let Some((_, ending)) = facts.name.as_deref().and_then(|name| name.rsplit_once('.')) {
        const LONGEST_ENDING: usize = 6;

        let ending: String = ending.chars().take(LONGEST_ENDING).collect();

        parts.push(ending.to_uppercase());
    }

    if let Some(seconds) = facts.seconds {
        parts.push(length_label(seconds));
    }

    match facts.pages {
        Some(1) => parts.push(String::from("1 page")),
        Some(pages) if pages > 1 => parts.push(format!("{pages} pages")),
        _ => {}
    }

    if let Some(size) = facts.size.and_then(|size| u64::try_from(size).ok()) {
        parts.push(size_label(size));
    }

    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_says_what_it_is() {
        let document = FileFacts {
            name: Some(String::from("Plan.pdf")),
            size: Some(2048),
            pages: Some(12),
            ..FileFacts::default()
        };

        assert_eq!(file_details(&document), "PDF · 12 pages · 2 kB");
        assert_eq!(file_details(&FileFacts::default()), "");
    }
}
