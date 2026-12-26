use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer};
use iced::{Element, Event, Fill, Length, Point, Rectangle, Renderer, Size, Theme, Vector};

use crate::app::Anchor;

const WINDOW_MARGIN: f32 = 8.0;

// puts something at a point of the window. without room below the point it goes above it, and
// it moves as far as it takes to stay inside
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

// the upper edge of something this high
fn upper_edge(at: Anchor, lead: f32, height: f32, window_height: f32) -> f32 {
    let below = at.point.y - lead;
    let above = at.point.y - height;

    let has_room_below = below + height <= window_height - WINDOW_MARGIN;
    let has_room_above = above >= WINDOW_MARGIN;

    if at.opens_up || (!has_room_below && has_room_above) {
        above
    } else {
        below
    }
}

fn keep_inside(wanted: f32, length: f32, window_length: f32) -> f32 {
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
        let size = content.size();

        let wanted_x = if self.at.opens_left {
            self.at.point.x - size.width
        } else {
            self.at.point.x - self.lead.x
        };
        let wanted_y = upper_edge(self.at, self.lead.y, size.height, window.height);

        let place = Point::new(
            keep_inside(wanted_x, size.width, window.width),
            keep_inside(wanted_y, size.height, window.height),
        );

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
    fn a_menu_goes_above_the_point_when_there_is_no_room_below() {
        let edge = |y, height| upper_edge(Point::new(0.0, y).into(), 40.0, height, 1000.0);

        assert_eq!(edge(500.0, 300.0), 460.0);
        assert_eq!(edge(900.0, 300.0), 600.0);
        // no room on either side, it is moved inside afterwards
        assert_eq!(edge(500.0, 900.0), 460.0);
    }
}
