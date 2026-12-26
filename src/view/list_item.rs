use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector, window};

// one item of a long list. iced asks everything in a list on every frame, also what is far
// away from the screen, and with some hundred messages that takes longer than to paint them
pub struct ListItem<'a, Message> {
    content: Element<'a, Message>,
}

pub fn list_item<'a, Message>(content: impl Into<Element<'a, Message>>) -> ListItem<'a, Message> {
    ListItem {
        content: content.into(),
    }
}

struct State {
    // what is in it hears once that it is far away now, a photo lets go of its picture then
    knows_it_is_far: bool,
}

// a new place and a new frame come all the time. anything else, like a button of the mouse
// that is let go, has to arrive everywhere
fn is_frequent(event: &Event) -> bool {
    matches!(
        event,
        Event::Window(window::Event::RedrawRequested(_))
            | Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::WheelScrolled { .. })
    )
}

impl<Message> Widget<Message, Theme, Renderer> for ListItem<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            knows_it_is_far: false,
        })
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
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
        // what is one screen away gets ready already
        let is_far = !layout.bounds().intersects(&viewport.expand(viewport.height));
        let state = tree.state.downcast_mut::<State>();

        if is_far && state.knows_it_is_far && is_frequent(event) {
            return;
        }

        if matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
            state.knows_it_is_far = is_far;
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
        if !layout.bounds().intersects(viewport) {
            return mouse::Interaction::None;
        }

        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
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
        if !layout.bounds().intersects(viewport) {
            return;
        }

        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        // here the viewport is not moved with the list, so the item has to be
        let place = layout.bounds() + translation;

        if !place.intersects(viewport) {
            return None;
        }

        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message: 'a> From<ListItem<'a, Message>> for Element<'a, Message> {
    fn from(item: ListItem<'a, Message>) -> Self {
        Element::new(item)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::cell::RefCell;
    use std::time::Instant;

    use iced::advanced::clipboard;
    use iced::{Pixels, Point};

    use crate::view::presence::{Distance, presence};
    use crate::view::style;

    #[test]
    fn it_hears_once_that_it_is_far_away() {
        let heard = RefCell::new(Vec::new());
        let content = presence(|distance| {
            heard.borrow_mut().push(distance);

            None::<()>
        });
        let mut item = list_item(content);
        let mut tree = Tree::new(&item as &dyn Widget<(), Theme, Renderer>);

        let renderer = Renderer::new(style::FONT, Pixels(16.0));
        let node = layout::Node::new(Size::new(100.0, 50.0));
        let frame = Event::Window(window::Event::RedrawRequested(Instant::now()));

        for top in [0.0, 1000.0, 1000.0, 0.0] {
            let viewport = Rectangle::new(Point::new(0.0, top), Size::new(100.0, 100.0));

            item.update(
                &mut tree,
                &frame,
                Layout::new(&node),
                mouse::Cursor::Unavailable,
                &renderer,
                &mut clipboard::Null,
                &mut Shell::new(&mut Vec::new()),
                &viewport,
            );
        }

        assert_eq!(
            *heard.borrow(),
            [Distance::Visible, Distance::Far, Distance::Visible]
        );
    }
}
