use iced::widget::{Row, Space, button, center, column, container, image, row, text, text_editor};
use iced::{Center, Element, Fill, Padding};

use super::conversation::do_on_enter;
use super::icon::{Icon, icon};
use super::spinner::spinner;
use super::style;
use crate::app::{CAPTION, Message, NewPicture, OpenChat, PicturePage, PicturesMessage};

const HEADER_HEIGHT: f32 = 64.0;
const SMALL_SIDE: f32 = 52.0;

// stands in the place of the chat until the pictures are sent
pub fn page<'a>(chat: &'a OpenChat, page: &'a PicturePage) -> Element<'a, Message> {
    let title = text(format!("Send to {}", chat.name))
        .size(16)
        .font(style::MEDIUM)
        .wrapping(text::Wrapping::None);
    let close = small_button(Icon::Close, PicturesMessage::Close);
    let header = container(row![close, container(title).width(Fill).clip(true)].spacing(12).align_y(Center))
        .height(HEADER_HEIGHT)
        .padding([0, 12])
        .align_y(Center);

    let shown = page.shown_picture();
    let large: Element<'_, Message> = match shown.and_then(|picture| picture.ready.as_ref()) {
        Some(ready) => image(&ready.large)
            .content_fit(iced::ContentFit::ScaleDown)
            .into(),
        None => spinner(32.0, |colors| colors.secondary).into(),
    };

    let content = column![
        header,
        container(center(large)).padding([8, 24]).height(Fill),
        shown.map(caption),
        strip(page),
    ];

    container(content)
        .style(style::fill(|colors| colors.chat))
        .into()
}

fn caption(picture: &NewPicture) -> Element<'_, Message> {
    let field = text_editor(&picture.caption)
        .id(CAPTION)
        .placeholder("Add a caption")
        .on_action(|action| Message::Pictures(PicturesMessage::Type(action)))
        .key_binding(|press| do_on_enter(press, Message::Pictures(PicturesMessage::Send)))
        .padding([10, 4])
        .size(15)
        .min_height(20)
        .max_height(120)
        .style(style::composer_input);
    let field = container(field)
        .max_width(640)
        .padding(Padding::new(6.0).left(16).right(16))
        .style(style::composer);

    container(field).center_x(Fill).padding([8, 24]).into()
}

fn strip(page: &PicturePage) -> Element<'_, Message> {
    let mut line = Row::new().spacing(6);

    for (place, picture) in page.pictures.iter().enumerate() {
        line = line.push(small_picture(picture, place, place == page.shown));
    }

    let add = button(center(icon(Icon::Add, 24.0, |colors| colors.text)))
        .width(SMALL_SIDE + 6.0)
        .height(SMALL_SIDE + 6.0)
        .style(style::outlined_button)
        .on_press(Message::Pictures(PicturesMessage::Choose));

    let line = line.push(add).wrap();

    let send = button(icon(Icon::Send, 24.0, |colors| colors.on_accent))
        .padding(12)
        .style(style::accent_button)
        .on_press_maybe(
            page.is_ready()
                .then_some(Message::Pictures(PicturesMessage::Send)),
        );

    container(row![container(line).center_x(Fill), send].spacing(16).align_y(Center))
        .padding(Padding::new(16.0).top(8))
        .into()
}

fn small_picture(picture: &NewPicture, place: usize, is_shown: bool) -> Element<'_, Message> {
    let small: Element<'_, Message> = match &picture.ready {
        Some(ready) => image(&ready.small)
            .width(SMALL_SIDE)
            .height(SMALL_SIDE)
            .into(),
        None => container(Space::new())
            .width(SMALL_SIDE)
            .height(SMALL_SIDE)
            .style(style::photo_box)
            .into(),
    };

    let show = button(small)
        .padding(3)
        .style(style::thumbnail(is_shown))
        .on_press(Message::Pictures(PicturesMessage::Show(place)));
    let remove = button(icon(Icon::Close, 14.0, style::photo_text))
        .padding(2)
        .style(style::photo_button)
        .on_press(Message::Pictures(PicturesMessage::Remove(place)));
    let remove = container(remove).align_right(Fill).padding(4);

    // a stack, the cross has to lie above the picture
    iced::widget::stack![show, remove].into()
}

fn small_button<'a>(shape: Icon, message: PicturesMessage) -> Element<'a, Message> {
    button(icon(shape, 24.0, |colors| colors.text))
        .padding(8)
        .style(style::round_button)
        .on_press(Message::Pictures(message))
        .into()
}
