use std::sync::{Mutex, MutexGuard, PoisonError};

use iced::advanced::image::{FilterMethod, Image, Renderer as _};
use iced::advanced::widget::Tree;
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer};
use iced::widget::{Space, button, column, container, mouse_area, right, row, stack, text};
use iced::{Center, Element, Event, Fill, Length, Rectangle, Renderer, Shrink, Size, Theme, window};

use super::super::hover::on_hover;
use super::super::icon::{Icon, icon};
use super::super::seek_bar::seek_bar;
use super::super::style;
use crate::app::{FilmMessage, Message, ViewerMessage};
use crate::media::film::Film;

const BAR_HEIGHT: f32 = 24.0;

pub fn film(film: &Mutex<Film>, scale: f32, is_silent: bool) -> Element<'_, Message> {
    let is_playing = lock(film).is_playing();
    let pictures = mouse_area(Pictures { film, scale }).on_press(send(FilmMessage::Press));
    let controls = controls(film, is_silent);

    // they stay while it is paused
    let controls = if is_playing { on_hover(controls).into() } else { controls };

    // as large as the pictures, the controls lie on them
    let film = stack![pictures, controls].width(Shrink).height(Shrink);

    container(film).center(Fill).into()
}

fn controls(film: &Mutex<Film>, is_silent: bool) -> Element<'_, Message> {
    let film = lock(film);
    let play = if film.is_playing() { Icon::Pause } else { Icon::Play };
    let speaker = if is_silent { Icon::Silent } else { Icon::Loud };

    let place = seek_bar(film.position() / film.seconds, BAR_HEIGHT, |share| {
        send(FilmMessage::Seek(share))
    })
    .colors(style::photo_text, style::film_line, style::photo_text);
    let speed = button(text(format!("{:.1}×", film.speed)).size(14).font(style::MEDIUM))
        .style(style::film_button)
        .on_press(send(FilmMessage::ChangeSpeed));

    let bar = row![
        sign(play, FilmMessage::Press),
        place,
        speed,
        sign(speaker, FilmMessage::ToggleSound),
    ]
    .spacing(12)
    .align_y(Center);

    column![
        right(sign(Icon::Fullscreen, FilmMessage::ToggleFullscreen)).padding(8),
        Space::new().height(Fill),
        container(bar).padding([10, 14]).style(style::film_shade),
    ]
    .into()
}

fn sign<'a>(shape: Icon, message: FilmMessage) -> Element<'a, Message> {
    button(icon(shape, 24.0, style::photo_text))
        .padding(4)
        .style(style::film_button)
        .on_press(send(message))
        .into()
}

fn send(message: FilmMessage) -> Message {
    Message::Viewer(ViewerMessage::Film(message))
}

fn lock(film: &Mutex<Film>) -> MutexGuard<'_, Film> {
    film.lock().unwrap_or_else(PoisonError::into_inner)
}

// plays by itself, without a message or a new view per picture
struct Pictures<'a> {
    film: &'a Mutex<Film>,
    // pixels of the screen per logical one
    scale: f32,
}

impl<Message> Widget<Message, Theme, Renderer> for Pictures<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Shrink, Shrink)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let (width, height) = lock(self.film).size;
        let room = limits.max();
        let share = f32::min(room.width / width, room.height / height);

        layout::Node::new(Size::new(width * share, height * share))
    }

    fn update(
        &mut self,
        _tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let Event::Window(window::Event::RedrawRequested(now)) = event else {
            return;
        };

        let room = layout.bounds().size() * self.scale;
        let mut film = lock(self.film);

        film.set_room(room.width.round() as u32, room.height.round() as u32);

        if let Some(wait) = film.advance() {
            shell.request_redraw_at(*now + wait);
        }
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let picture = lock(self.film).shown.clone();
        let Some(size) = renderer.measure_image(&picture) else {
            return;
        };

        let bounds = layout.bounds();
        let width = size.width as f32 / self.scale;

        // the window has a new size, and the picture for it is on its way
        if (width - bounds.width).abs() > 1.0 {
            renderer.draw_image(Image::new(picture), bounds, bounds);

            return;
        }

        // on whole pixels it is copied, anywhere else each of them is computed again
        let snap = |start: f32| ((start * self.scale).round() + 0.01) / self.scale;
        let place = Rectangle {
            x: snap(bounds.x),
            y: snap(bounds.y),
            width,
            height: size.height as f32 / self.scale,
        };
        let picture = Image::new(picture).filter_method(FilterMethod::Nearest);

        renderer.draw_image(picture, place, place);
    }
}

impl<'a, Message: 'a> From<Pictures<'a>> for Element<'a, Message> {
    fn from(pictures: Pictures<'a>) -> Self {
        Element::new(pictures)
    }
}
