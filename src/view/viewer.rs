mod film;
mod zoomable;

use iced::widget::{Row, Space, button, center, column, container, image, opaque, row, stack, text};
use iced::{Center, Element, Fill, Size};

use super::avatar::avatar;
use super::ellipsis::ellipsis;
use super::icon::{Icon, icon};
use super::spinner::spinner;
use super::{photo, style, time};
use crate::app::{
    App, MOST_THUMBNAILS, Message, MessageAction, OpenFilm, PhotoMessage, PhotoState, THUMBNAIL_SIDE, Viewer,
    ViewerMessage, can_be_answered,
};
use crate::store;

use self::zoomable::zoomable;

const BAR_HEIGHT: f32 = 64.0;
const THUMBNAIL_GAP: f32 = 6.0;

pub fn view<'a>(app: &'a App, viewer: &'a Viewer) -> Element<'a, Message> {
    let middle = row![
        arrow(Icon::Previous, viewer.has_previous(), ViewerMessage::Previous),
        open_photo(app, viewer),
        arrow(Icon::Next, viewer.has_next(), ViewerMessage::Next),
    ]
    .spacing(12)
    .align_y(Center)
    .height(Fill);

    let mut parts = column![top_bar(app, &viewer.message), middle].padding([0, 16]);

    if !viewer.message.text.is_empty() {
        let words = text(viewer.message.text.as_str()).size(15).center();

        parts = parts.push(container(words).center_x(Fill).max_height(120).padding([10, 80]));
    }

    let page = container(parts.push(strip(app, viewer)))
        .width(Fill)
        .height(Fill)
        .style(style::fill(|colors| colors.surface));

    opaque(page)
}

fn top_bar<'a>(app: &'a App, message: &'a store::Message) -> Element<'a, Message> {
    let (sender, name) = if message.from_me {
        (app.own_id.as_deref().unwrap_or(store::ME), "You")
    } else {
        (message.sender.as_str(), message.sender_name.as_str())
    };

    let sent_at = text(time::full_label(message.sent_at))
        .size(13)
        .style(style::ink(|colors| colors.secondary));
    let names = column![ellipsis(name, 16.0, |colors| colors.text), sent_at].spacing(1);

    let mut line = row![avatar(app, sender, name, 40.0), names]
        .spacing(12)
        .align_y(Center);

    let act = |action| Message::Act(message.id.clone(), action);

    if can_be_answered(message) {
        let (star, star_action) = if message.is_starred {
            (Icon::Star, MessageAction::Unstar)
        } else {
            (Icon::StarLine, MessageAction::Star)
        };

        line = line
            .push(bar_button(Icon::Reply, act(MessageAction::Reply)))
            .push(bar_button(star, act(star_action)))
            .push(bar_button(Icon::Forward, act(MessageAction::Forward)));
    }

    let line = line
        .push(bar_button(Icon::Save, act(MessageAction::SaveAs)))
        .push(bar_button(Icon::Close, Message::Viewer(ViewerMessage::Close)));

    container(line).height(BAR_HEIGHT).align_y(Center).into()
}

fn bar_button<'a>(shape: Icon, message: Message) -> Element<'a, Message> {
    button(icon(shape, 24.0, |colors| colors.text))
        .padding(8)
        .style(style::round_button)
        .on_press(message)
        .into()
}

// keeps its place when there is nothing further
fn arrow<'a>(shape: Icon, is_active: bool, message: ViewerMessage) -> Element<'a, Message> {
    if !is_active {
        return Space::new().width(40).into();
    }

    bar_button(shape, Message::Viewer(message))
}

fn open_photo<'a>(app: &App, viewer: &'a Viewer) -> Element<'a, Message> {
    if let Some(OpenFilm::Ready(film)) = &viewer.film {
        return film::film(film, app.appearance.scale, app.film_volume);
    }

    let photo = viewer.photo();
    let picture = photo.and_then(|photo| photo.picture.as_ref());

    // the thumbnail is much smaller than the photo it stands in for
    let own_size = match (viewer.message.media_size, picture) {
        (Some((width, height)), _) => Size::new(width as f32, height as f32),
        (None, Some(picture)) => Size::new(picture.width, picture.height),
        (None, None) => Size::ZERO,
    };
    // a video that is on its way, or that another program shows
    let is_loading = viewer.message.kind.is_video()
        && !matches!(viewer.film, Some(OpenFilm::Failed));
    let shown = zoomable(picture.map(|picture| &picture.handle), own_size, viewer.zoom);

    let label = match photo.map(|photo| &photo.state) {
        Some(PhotoState::Failed) => String::from("Retry"),
        Some(PhotoState::TooBig(size)) => photo::size_label(*size),
        _ if is_loading => {
            return stack![shown, center(spinner(40.0, style::photo_text))].into();
        }
        _ => return shown.into(),
    };

    let id = viewer.message.id.clone();
    let load = Message::Viewer(ViewerMessage::Photo(id, PhotoMessage::Load));

    stack![shown, center(photo::load_button(label, load))].into()
}

fn strip<'a>(app: &App, viewer: &'a Viewer) -> Element<'a, Message> {
    // two for each step to the side, and one in the middle
    let room = app.window_width / (THUMBNAIL_SIDE + THUMBNAIL_GAP);
    let to_each_side = usize::min(((room - 2.0) / 2.0).max(0.0) as usize, MOST_THUMBNAILS);

    let mut line = Row::new().spacing(THUMBNAIL_GAP);

    for (id, thumbnail) in viewer.strip(to_each_side) {
        let picture: Element<'_, Message> = match thumbnail {
            Some(handle) => image(handle)
                .width(THUMBNAIL_SIDE)
                .height(THUMBNAIL_SIDE)
                .into(),
            None => container(Space::new())
                .width(THUMBNAIL_SIDE)
                .height(THUMBNAIL_SIDE)
                .style(style::photo_box)
                .into(),
        };

        let thumbnail = button(picture)
            .padding(3)
            .style(style::thumbnail(id == viewer.message.id))
            .on_press_with(move || Message::Viewer(ViewerMessage::Open(String::from(id))));

        line = line.push(thumbnail);
    }

    container(line).center_x(Fill).padding([14, 0]).into()
}
