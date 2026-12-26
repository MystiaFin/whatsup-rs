use std::sync::{Mutex, MutexGuard, PoisonError};

use iced::advanced::widget::Tree;
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer};
use iced::widget::image;
use iced::{
    ContentFit, Element, Event, Length, Rectangle, Renderer, Rotation, Size, Theme, border, window,
};

use crate::picture::Player;

/// Plays by itself, without a message or a new view per frame.
pub struct Animation<'a> {
    player: &'a Mutex<Player>,
    size: Size,
}

pub fn animation(player: &Mutex<Player>, width: f32, height: f32) -> Animation<'_> {
    Animation {
        player,
        size: Size::new(width, height),
    }
}

impl Animation<'_> {
    fn player(&self) -> MutexGuard<'_, Player> {
        self.player.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Animation<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.size.width), Length::Fixed(self.size.height))
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        _limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(self.size)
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
        viewport: &Rectangle,
    ) {
        let Event::Window(window::Event::RedrawRequested(now)) = event else {
            return;
        };

        if !layout.bounds().intersects(viewport) {
            return;
        }

        if let Some(next) = self.player().advance(*now) {
            shell.request_redraw_at(next);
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
            &self.player().frame.handle,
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

impl<'a, Message: 'a> From<Animation<'a>> for Element<'a, Message> {
    fn from(animation: Animation<'a>) -> Self {
        Element::new(animation)
    }
}
