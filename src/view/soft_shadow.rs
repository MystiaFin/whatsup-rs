use iced::advanced::renderer::Quad;
use iced::advanced::widget::Tree;
use iced::advanced::{Layout, Renderer as _, Widget, layout, mouse, renderer};
use iced::{Color, Element, Fill, Length, Rectangle, Renderer, Size, Theme, border};

use super::over::under;

// how far the shadow goes past the edge
const REACH: f32 = 9.0;
const STEPS: usize = 9;
const DROP: f32 = 2.0;
// what it needs on every side
pub const ROOM: f32 = REACH + DROP;
// right at the edge, all steps together
const STRENGTH: f32 = 0.1;

/*
 * the shadow of iced ignores the part that is painted again, so it gets darker with every
 * highlight that moves on top of it. these are plain shapes, larger and larger and nearly
 * invisible, and the renderer cuts those like everything else
 */
struct SoftShadow {
    radius: f32,
}

// for menus, dialogs and buttons that float
pub fn lifted<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    radius: f32,
) -> Element<'a, Message> {
    under(Element::new(SoftShadow { radius }), content).into()
}

impl<Message> Widget<Message, Theme, Renderer> for SoftShadow {
    fn size(&self) -> Size<Length> {
        Size::new(Fill, Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.max())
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
        let step_sum = (STEPS * (STEPS + 1) / 2) as f32;

        for step in 1..=STEPS {
            let distance = REACH * (STEPS + 1 - step) as f32 / STEPS as f32;
            // the outer ones are weaker, so the edge of the shadow cannot be seen
            let strength = STRENGTH * step as f32 / step_sum;

            let mut bounds = layout.bounds().expand(distance);
            bounds.y += DROP;

            renderer.fill_quad(
                Quad {
                    bounds,
                    border: border::rounded(self.radius + distance),
                    ..Quad::default()
                },
                Color::BLACK.scale_alpha(strength),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::advanced::graphics::Viewport;
    use iced::widget::container;
    use iced::{Padding, Pixels, Point};
    use tiny_skia::{Mask, Pixmap};

    use crate::view::style;

    const SCALE: f32 = 1.25;

    #[test]
    fn painting_a_part_again_changes_nothing() {
        let popup = container("").width(120).height(80).style(style::popup(style::POPUP_RADIUS));
        let mut element: Element<'_, ()> = container(lifted(popup, style::POPUP_RADIUS))
            .padding(Padding::new(20.0))
            .into();

        let size = Size::new(160.0, 120.0);
        let window = Rectangle::with_size(size);
        let mut renderer = Renderer::new(style::FONT, Pixels(16.0));
        let mut tree = Tree::new(&element);
        let limits = layout::Limits::new(Size::ZERO, size);
        let node = element
            .as_widget_mut()
            .layout(&mut tree, &renderer, &limits);

        renderer.reset(window);
        element.as_widget().draw(
            &tree,
            &mut renderer,
            &style::theme(false),
            &renderer::Style::default(),
            Layout::new(&node),
            mouse::Cursor::Unavailable,
            &window,
        );

        let physical = Size::new((size.width * SCALE) as u32, (size.height * SCALE) as u32);
        let viewport = Viewport::with_physical_size(physical, SCALE);
        let mut pixels = Pixmap::new(physical.width, physical.height).expect("it has a size");
        let mut mask = Mask::new(physical.width, physical.height).expect("it has a size");
        let mut paint = |part: Rectangle| {
            renderer.draw(
                &mut pixels.as_mut(),
                &mut mask,
                &viewport,
                &[part],
                Color::WHITE,
            );

            pixels.data().to_vec()
        };

        let full = paint(window);
        assert!(full.chunks(4).any(|pixel| pixel[0] < 250), "there is a shadow");

        // in the middle, over an edge, and over a corner
        for corner in [Point::new(50.0, 40.0), Point::new(8.0, 40.0), Point::new(9.3, 85.7)] {
            for _ in 0..5 {
                let part = Rectangle::new(corner, Size::new(40.0, 30.0));

                let largest_change = paint(part)
                    .iter()
                    .zip(&full)
                    .map(|(now, before)| now.abs_diff(*before))
                    .max();

                // a cut shape is rounded differently, by one step of 255
                assert!(largest_change <= Some(1), "it changed at {corner:?}");
            }
        }
    }
}
