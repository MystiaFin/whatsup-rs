use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer};
use iced::{Element, Event, Fill, Length, Point, Rectangle, Renderer, Size, Theme, Vector};

use crate::app::Anchor;

pub const WINDOW_MARGIN: f32 = 8.0;

// puts something at a point of the window. the lead is how much of it lies to the left of the
// point and above it. without room it goes to the other side
pub struct Placed<'a, Message> {
    content: Element<'a, Message>,
    at: Anchor,
    lead: Vector,
}

pub fn placed<'a, Message>(
    content: impl Into<Element<'a, Message>>,
    at: Anchor,
    lead: Vector,
) -> Placed<'a, Message> {
    Placed {
        content: content.into(),
        at,
        lead,
    }
}

fn place(at: Anchor, lead: Vector, size: Size, window: Size) -> Point {
    let right = at.point.x - lead.x;
    let below = at.point.y - lead.y;

    let has_room_right = right + size.width <= window.width - WINDOW_MARGIN;
    let has_room_below = below + size.height <= window.height - WINDOW_MARGIN;

    // what lies around the point is only pushed inside
    let is_around = lead.x != 0.0;
    let opens_left = !is_around && (at.opens_left || !has_room_right);

    let x = if opens_left {
        at.point.x - size.width
    } else {
        right
    };
    let y = if at.opens_up || !has_room_below {
        at.point.y - size.height
    } else {
        below
    };

    Point::new(
        keep_inside(x, size.width, window.width),
        keep_inside(y, size.height, window.height),
    )
}

pub fn keep_inside(wanted: f32, length: f32, window_length: f32) -> f32 {
    let furthest = f32::max(window_length - length - WINDOW_MARGIN, WINDOW_MARGIN);

    wanted.clamp(WINDOW_MARGIN, furthest)
}

impl<Message> Widget<Message, Theme, Renderer> for Placed<'_, Message> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size::new(Fill, Fill)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let window = limits.max();
        let room = layout::Limits::new(Size::ZERO, window).shrink(Size::new(
            WINDOW_MARGIN * 2.0,
            WINDOW_MARGIN * 2.0,
        ));

        let content = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, &room);

        let place = place(self.at, self.lead, content.size(), window);

        layout::Node::with_children(window, vec![content.move_to(place)])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        for content_layout in layout.children() {
            self.content.as_widget_mut().operate(
                &mut tree.children[0],
                content_layout,
                renderer,
                operation,
            );
        }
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
        for content_layout in layout.children() {
            self.content.as_widget_mut().update(
                &mut tree.children[0],
                event,
                content_layout,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        layout
            .children()
            .map(|content_layout| {
                self.content.as_widget().mouse_interaction(
                    &tree.children[0],
                    content_layout,
                    cursor,
                    viewport,
                    renderer,
                )
            })
            .max()
            .unwrap_or_default()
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
        for content_layout in layout.children() {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                content_layout,
                cursor,
                viewport,
            );
        }
    }
}

impl<'a, Message: 'a> From<Placed<'a, Message>> for Element<'a, Message> {
    fn from(placed: Placed<'a, Message>) -> Self {
        Element::new(placed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_menu_stays_inside_the_window() {
        assert_eq!(keep_inside(100.0, 200.0, 800.0), 100.0);
        assert_eq!(keep_inside(700.0, 200.0, 800.0), 592.0);
        assert_eq!(keep_inside(-5.0, 200.0, 800.0), 8.0);

        // a window that is too small still shows the start of it
        assert_eq!(keep_inside(50.0, 900.0, 800.0), 8.0);
    }

    #[test]
    fn a_menu_changes_sides_only_without_room() {
        let window = Size::new(1000.0, 800.0);
        let size = Size::new(200.0, 300.0);
        let opened = |x, y| place(Point::new(x, y).into(), Vector::ZERO, size, window);

        assert_eq!(opened(100.0, 100.0), Point::new(100.0, 100.0));
        assert_eq!(opened(700.0, 450.0), Point::new(700.0, 450.0));
        assert_eq!(opened(900.0, 100.0), Point::new(700.0, 100.0));
        assert_eq!(opened(100.0, 700.0), Point::new(100.0, 400.0));
    }

    #[test]
    fn a_menu_can_lie_around_the_point() {
        let window = Size::new(1000.0, 800.0);
        let size = Size::new(200.0, 300.0);
        let opened = |x, y| place(Point::new(x, y).into(), Vector::new(100.0, 40.0), size, window);

        assert_eq!(opened(500.0, 300.0), Point::new(400.0, 260.0));
        // pushed inside, not to the other side
        assert_eq!(opened(950.0, 300.0), Point::new(792.0, 260.0));
        assert_eq!(opened(500.0, 700.0), Point::new(400.0, 400.0));
    }
}
