use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer};
use iced::time::Instant;
use iced::widget::image;
use iced::{
    ContentFit, Element, Event, Length, Rectangle, Renderer, Rotation, Size, Theme, border, window,
};

use crate::picture::Frame;

/// Plays the frames by itself, without a message or a new view per frame.
pub struct Animation<'a> {
    frames: &'a [Frame],
    side: f32,
}

pub fn animation(frames: &[Frame], side: f32) -> Animation<'_> {
    Animation { frames, side }
}

#[derive(Default)]
struct State {
    index: usize,
    shown_at: Option<Instant>,
}

impl<Message> Widget<Message, Theme, Renderer> for Animation<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.side), Length::Fixed(self.side))
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        _limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(Size::new(self.side, self.side))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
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

        let is_visible = layout.bounds().intersects(viewport);

        if self.frames.len() < 2 || !is_visible {
            return;
        }

        let state = tree.state.downcast_mut::<State>();

        // the frames can be swapped for fewer ones at any time
        if state.index >= self.frames.len() {
            state.index = 0;
        }

        let shown_at = *state.shown_at.get_or_insert(*now);
        let is_over = *now >= shown_at + self.frames[state.index].delay;

        if is_over {
            state.index = (state.index + 1) % self.frames.len();
            state.shown_at = Some(*now);
        }

        let shown_at = state.shown_at.unwrap_or(*now);

        shell.request_redraw_at(shown_at + self.frames[state.index].delay);
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();

        let Some(frame) = self.frames.get(state.index).or(self.frames.first()) else {
            return;
        };

        image::draw(
            renderer,
            layout,
            &frame.handle,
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
