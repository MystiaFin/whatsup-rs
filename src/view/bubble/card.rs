use iced::widget::{Space, button, column, container, image, row, text};
use iced::{Center, Element, Fill};

use super::super::style;
use super::super::{ellipsis::ellipsis, photo};
use crate::app::{Message, Photo, site_of, split_links};
use crate::store::{self, CardPicture, LinkCard};

pub const WIDTH: f32 = 330.0;
const SMALL_PICTURE: f32 = 86.0;

// what is behind the link in a message, as its sender saw it
pub fn view<'a>(message: &'a store::Message, photo: Option<&'a Photo>) -> Option<Element<'a, Message>> {
    let card = message.card.as_ref()?;
    // the one that can be read in the text, a card could claim another
    let address = split_links(&message.text)
        .into_iter()
        .find_map(|part| part.address)?;
    let words = words(card, site_of(&address));

    let content: Element<'_, Message> = match card.picture {
        CardPicture::None => words,
        CardPicture::Small => {
            let picture = picture(message, photo, SMALL_PICTURE, SMALL_PICTURE);

            row![container(picture).padding([8, 0]), words]
                .padding(iced::padding::left(8))
                .align_y(Center)
                .into()
        }
        CardPicture::Large => {
            let (width, height) = photo::size_of(message, photo);

            column![picture(message, photo, width, height), words].into()
        }
    };

    let card = button(container(content).width(WIDTH).style(style::quote_box))
        .padding(0)
        .style(style::bare_button)
        .on_press(Message::OpenLink(address));

    Some(card.into())
}

fn words<'a>(card: &'a LinkCard, site: String) -> Element<'a, Message> {
    let title = text(first_letters(&card.title, 80))
        .size(14)
        .font(style::MEDIUM)
        .width(Fill);
    let description = (!card.description.trim().is_empty())
        .then(|| ellipsis(card.description.as_str(), 12.5, |colors| colors.secondary));
    let site = ellipsis(site, 12.0, |colors| colors.secondary);

    container(column![title].push(description).push(site).spacing(4))
        .padding([8, 9])
        .into()
}

// two lines, the end of a longer one says little
fn first_letters(words: &str, most: usize) -> String {
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");

    if words.chars().count() <= most {
        return words;
    }

    let start: String = words.chars().take(most).collect();

    format!("{}…", start.trim_end())
}

fn picture<'a>(
    message: &'a store::Message,
    photo: Option<&'a Photo>,
    width: f32,
    height: f32,
) -> Element<'a, Message> {
    let picture: Element<'_, Message> = match photo.and_then(|photo| photo.picture.as_ref()) {
        Some(picture) => image(&picture.handle).width(width).height(height).into(),
        None => container(Space::new().width(width).height(height))
            .style(style::photo_box)
            .into(),
    };

    super::over(picture, photo::follow_scrolling(message, photo)).into()
}
