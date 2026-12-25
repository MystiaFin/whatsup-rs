use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};

/*
 * tells about events of the whole window. iced has a subscription for this, but that one gets
 * every move of the pointer through a queue of 100 before it can pick, and what does not fit
 * is lost. here each event comes by once, no matter how many there are
 */
pub struct Events<'a, Message> {
    content: Element<'a, Message>,
    read: fn(&Event) -> Option<Message>,
}

pub fn with_events<'a, Message>(
    content: impl Into<Element<'a, Message>>,
    read: fn(&Event) -> Option<Message>,
) -> Events<'a, Message> {
    Events {
        content: content.into(),
        read,
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Events<'_, Message> {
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
        // also when a field below takes the event for itself
        if let Some(message) = (self.read)(event) {
            shell.publish(message);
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
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message: 'a> From<Events<'a, Message>> for Element<'a, Message> {
    fn from(events: Events<'a, Message>) -> Self {
        Element::new(events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{App, Message, read_event};
    use crate::store::Store;
    use crate::view::style;
    use iced::advanced::clipboard;
    use iced::keyboard::{self, Key, Location, Modifiers, key};
    use iced::{Pixels, Point};
    use std::path::Path;
    use std::sync::Arc;

    fn escape() -> Event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(key::Named::Escape),
            modified_key: Key::Named(key::Named::Escape),
            physical_key: key::Physical::Code(key::Code::Escape),
            location: Location::Standard,
            modifiers: Modifiers::empty(),
            text: None,
            repeat: false,
        })
    }

    #[test]
    fn no_key_is_lost_between_many_moves_of_the_pointer() {
        let store = Store::open(Path::new(":memory:")).expect("failed to open store");
        let app = App::new(Arc::new(store)).0;
        let renderer = Renderer::new(style::FONT, Pixels(16.0));
        let size = Size::new(900.0, 600.0);

        let mut element = crate::view::view(&app);
        let mut tree = Tree::new(&element);
        let node = element.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, size),
        );
        let mut messages = Vec::new();
        let mut shell = Shell::new(&mut messages);

        for step in 0..1000 {
            let position = Point::new(step as f32, 10.0);
            let moved = Event::Mouse(mouse::Event::CursorMoved { position });
            let event = if step == 500 { escape() } else { moved };

            element.as_widget_mut().update(
                &mut tree,
                &event,
                Layout::new(&node),
                mouse::Cursor::Available(position),
                &renderer,
                &mut clipboard::Null,
                &mut shell,
                &Rectangle::with_size(size),
            );
        }

        assert!(matches!(messages[..], [Message::Escape]));
        assert!(read_event(&escape()).is_some());
    }
}
