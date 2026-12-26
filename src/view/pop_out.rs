use std::cell::RefCell;
use std::time::{Duration, Instant};

use iced::advanced::image::{self, Handle, Renderer as _};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, overlay, renderer};
use iced::animation::Easing;
use iced::{
    Color, Element, Event, Length, Pixels, Point, Rectangle, Renderer, Size, Theme, Vector, window,
};

use super::{soft_shadow, style};

const DURATION: Duration = Duration::from_millis(130);
const FIRST_SIZE: f32 = 0.85;

/*
 * grows and fades in when it opens. the renderer can neither fade a group of things nor scale
 * emojis fast enough, so the content is painted once to a picture and that one moves. it takes
 * clicks at its final place from the start
 */
pub struct PopOut<'a, Message> {
    content: Element<'a, Message>,
    // a point of the window, or the closest one to it inside the content
    origin: Point,
    // pixels of the screen per logical one
    scale: f32,
    // says what it is, something else plays again
    name: String,
}

pub fn pop_out<'a, Message>(
    content: impl Into<Element<'a, Message>>,
    origin: Point,
    scale: f32,
    name: String,
) -> PopOut<'a, Message> {
    PopOut {
        content: content.into(),
        origin,
        scale,
        name,
    }
}

#[derive(Default)]
struct State {
    name: String,
    // none until there is a picture, painting it must not shorten the way
    started: Option<Instant>,
    // from 0 to 1, none while nothing moves
    progress: Option<f32>,
    has_ended: bool,
    picture: RefCell<Option<Handle>>,
}

impl State {
    fn new(name: &str) -> Self {
        Self {
            name: String::from(name),
            ..Self::default()
        }
    }

    // true while there is more to come
    fn advance(&mut self, now: Instant) -> bool {
        if self.has_ended {
            return false;
        }

        if self.picture.get_mut().is_none() {
            self.progress = Some(0.0);

            return true;
        }

        let started = *self.started.get_or_insert(now);
        let elapsed = now.saturating_duration_since(started);

        if elapsed >= DURATION {
            self.progress = None;
            self.picture.take();
            self.has_ended = true;

            return false;
        }

        self.progress = Some(elapsed.as_secs_f32() / DURATION.as_secs_f32());

        true
    }
}

// what is painted, with the shadow. starts on a whole pixel of the screen
fn painted_area(bounds: Rectangle, scale: f32) -> Rectangle {
    let area = bounds.expand(soft_shadow::ROOM) * scale;
    let start = Point::new(area.x.floor(), area.y.floor());
    let end = Point::new((area.x + area.width).ceil(), (area.y + area.height).ceil());

    Rectangle::new(start, Size::new(end.x - start.x, end.y - start.y)) * (1.0 / scale)
}

fn grown(area: Rectangle, origin: Point, size: f32) -> Rectangle {
    Rectangle {
        x: origin.x + (area.x - origin.x) * size,
        y: origin.y + (area.y - origin.y) * size,
        width: area.width * size,
        height: area.height * size,
    }
}

// the renderer gives colours that are already mixed with their strength
fn take_strength_out(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let strength = u32::from(pixel[3]);

        if strength == 0 || strength == 255 {
            continue;
        }

        for color in &mut pixel[..3] {
            *color = (u32::from(*color) * 255 / strength).min(255) as u8;
        }
    }
}

impl<Message> PopOut<'_, Message> {
    fn paint(
        &self,
        tree: &Tree,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        area: Rectangle,
    ) -> Handle {
        let mut renderer = Renderer::new(style::FONT, Pixels(16.0));
        let to_start = Vector::new(-area.x, -area.y);

        renderer.reset(Rectangle::with_size(area.size()));
        renderer.with_translation(to_start, |renderer| {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                layout,
                mouse::Cursor::Unavailable,
                &area,
            );
        });

        let width = (area.width * self.scale).round() as u32;
        let height = (area.height * self.scale).round() as u32;
        let mut pixels =
            renderer.screenshot(Size::new(width, height), self.scale, Color::TRANSPARENT);
        take_strength_out(&mut pixels);
        Handle::from_rgba(width, height, pixels)
    }
}

impl<Message> Widget<Message, Theme, Renderer> for PopOut<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::new(&self.name))
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        let state = tree.state.downcast_mut::<State>();

        if state.name != self.name {
            *state = State::new(&self.name);
        }

        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(now)) = event
            && tree.state.downcast_mut::<State>().advance(*now)
        {
            shell.request_redraw();
        }

        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();

        let Some(progress) = state.progress else {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                layout,
                cursor,
                viewport,
            );

            return;
        };

        let bounds = layout.bounds();
        let area = painted_area(bounds, self.scale);
        let picture = state
            .picture
            .borrow_mut()
            .get_or_insert_with(|| self.paint(tree, theme, style, layout, area))
            .clone();

        let origin = Point::new(
            self.origin.x.clamp(bounds.x, bounds.x + bounds.width),
            self.origin.y.clamp(bounds.y, bounds.y + bounds.height),
        );
        let progress = Easing::EaseOutCubic.value(progress);
        let size = FIRST_SIZE + (1.0 - FIRST_SIZE) * progress;

        let picture = image::Image::new(picture)
            .filter_method(image::FilterMethod::Linear)
            .opacity(progress);

        renderer.draw_image(picture, grown(area, origin, size), *viewport);
    }
}

impl<'a, Message: 'a> From<PopOut<'a, Message>> for Element<'a, Message> {
    fn from(pop_out: PopOut<'a, Message>) -> Self {
        Element::new(pop_out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_only_moves_for_a_moment() {
        let start = Instant::now();
        let mut state = State::new("menu");

        assert!(state.advance(start));
        assert_eq!(state.progress, Some(0.0));
        state.picture = RefCell::new(Some(Handle::from_rgba(1, 1, vec![0; 4])));

        let start = start + DURATION;
        assert!(state.advance(start));
        assert!(state.advance(start + DURATION / 2));
        assert_eq!(state.progress, Some(0.5));
        assert!(!state.advance(start + DURATION));
        assert!(state.progress.is_none());

        // later frames have other reasons
        assert!(!state.advance(start + DURATION * 9));
    }

    #[test]
    fn it_grows_from_its_origin() {
        let area = Rectangle::new(Point::new(100.0, 40.0), Size::new(50.0, 20.0));
        let corner = Point::new(150.0, 60.0);

        assert_eq!(grown(area, corner, 1.0), area);

        let small = grown(area, corner, 0.5);
        assert_eq!(small.position() + Vector::new(small.width, small.height), corner);
    }
}
