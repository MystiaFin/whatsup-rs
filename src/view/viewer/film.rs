use std::sync::{Mutex, MutexGuard, PoisonError};

use iced::advanced::widget::Tree;
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer};
use iced::widget::{button, column, container, image, mouse_area, row, text};
use iced::{
    Center, ContentFit, Element, Event, Fill, Length, Rectangle, Renderer, Rotation, Size, Theme,
    border, window,
};

use super::super::icon::{Icon, icon};
use super::super::photo::length_label;
use super::super::seek_bar::seek_bar;
use super::super::style::{self, Pick};
use crate::app::{FilmMessage, Message, ViewerMessage};
use crate::media::film::Film;
use crate::media::playback::State;

const WIDEST_BAR: f32 = 900.0;
const VOLUME_WIDTH: f32 = 90.0;
const BAR_HEIGHT: f32 = 24.0;

pub fn film(film: &Mutex<Film>, scale: f32, volume: f32) -> Element<'_, Message> {
    let playback = &lock(film).playback;
    let position = playback.position().seconds();
    let seconds = playback.seconds().unwrap_or(0.0);
    let is_playing = playback.state() == State::Playing;

    let send = |message| Message::Viewer(ViewerMessage::Film(message));
    let sign = |shape, message| {
        button(icon(shape, 26.0, |colors| colors.text))
            .padding(6)
            .style(style::round_button)
            .on_press(send(message))
    };
    let time = |seconds: f64| {
        text(length_label(seconds.round() as u32))
            .size(13)
            .style(style::ink(|colors| colors.secondary))
    };

    let line: (Pick, Pick, Pick) = (
        |colors| colors.accent,
        |colors| colors.popup_line,
        |colors| colors.accent,
    );
    let place = seek_bar(position / seconds, BAR_HEIGHT, move |share| {
        send(FilmMessage::Seek(share))
    })
    .colors(line.0, line.1, line.2);
    let loudness = seek_bar(f64::from(volume), BAR_HEIGHT, move |volume| {
        send(FilmMessage::SetVolume(volume))
    })
    .colors(line.0, line.1, line.2);

    let (play, speaker) = (
        if is_playing { Icon::Pause } else { Icon::Play },
        if volume > 0.0 { Icon::Loud } else { Icon::Silent },
    );
    let bar = row![
        sign(play, FilmMessage::Press),
        time(position),
        place,
        time(seconds),
        sign(speaker, FilmMessage::ToggleSound),
        container(loudness).width(VOLUME_WIDTH),
    ]
    .spacing(10)
    .align_y(Center);

    let pictures = mouse_area(Pictures { film, scale }).on_press(send(FilmMessage::Press));

    column![
        pictures,
        container(container(bar).max_width(WIDEST_BAR)).center_x(Fill)
    ]
    .spacing(8)
    .into()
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
        Size::new(Fill, Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::atomic(limits, Fill, Fill)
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

        film.set_room(room.width as u32, room.height as u32);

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
        image::draw(
            renderer,
            layout,
            &lock(self.film).shown,
            None,
            border::Radius::default(),
            ContentFit::Contain,
            image::FilterMethod::Linear,
            Rotation::default(),
            1.0,
            1.0,
        );
    }
}

impl<'a, Message: 'a> From<Pictures<'a>> for Element<'a, Message> {
    fn from(pictures: Pictures<'a>) -> Self {
        Element::new(pictures)
    }
}
