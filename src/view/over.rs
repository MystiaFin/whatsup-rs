use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};

// Puts one thing on top of another that sets the size, like a stack. A stack gives each part
// a layer of its own, which costs time in every frame. Without it the renderer decides what is
// on top: text over pictures over backgrounds.
pub struct Over<'a, Message> {
    // the lower one first
    parts: [Element<'a, Message>; 2],
    // the part that sets the size
    main: usize,
    // the upper one covers all of the lower one, which keeps its state but is not painted
    hides_base: bool,
}

pub fn over<'a, Message>(
    base: impl Into<Element<'a, Message>>,
    top: impl Into<Element<'a, Message>>,
) -> Over<'a, Message> {
    Over {
        parts: [base.into(), top.into()],
        main: 0,
        hides_base: false,
    }
}

impl<Message> Over<'_, Message> {
    pub fn hide_base(self, hides_base: bool) -> Self {
        Self { hides_base, ..self }
    }

    // the lower one does not see the pointer while it is hidden
    fn cursor_for(&self, part: usize, cursor: mouse::Cursor) -> mouse::Cursor {
        if self.is_hidden(part) {
            mouse::Cursor::Unavailable
        } else {
            cursor
        }
    }

    fn is_hidden(&self, part: usize) -> bool {
        self.hides_base && part == 0
    }
}

// the same with the size of the upper one
pub fn under<'a, Message>(
    base: impl Into<Element<'a, Message>>,
    top: impl Into<Element<'a, Message>>,
) -> Over<'a, Message> {
    Over {
        main: 1,
        ..over(base, top)
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Over<'_, Message> {
    fn children(&self) -> Vec<Tree> {
        self.parts.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.parts);
    }

    fn size(&self) -> Size<Length> {
        self.parts[self.main].as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let main = self.parts[self.main].as_widget_mut().layout(
            &mut tree.children[self.main],
            renderer,
            limits,
        );
        let size = main.size();

        let other = 1 - self.main;
        let fitted = self.parts[other].as_widget_mut().layout(
            &mut tree.children[other],
            renderer,
            &layout::Limits::new(Size::ZERO, size),
        );

        let nodes = if self.main == 0 {
            vec![main, fitted]
        } else {
            vec![fitted, main]
        };

        layout::Node::with_children(size, nodes)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            for ((part, tree), layout) in self
                .parts
                .iter_mut()
                .zip(&mut tree.children)
                .zip(layout.children())
            {
                part.as_widget_mut()
                    .operate(tree, layout, renderer, operation);
            }
        });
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
        let cursors = [0, 1].map(|part| self.cursor_for(part, cursor));
        let parts = self.parts.iter_mut().zip(&mut tree.children);

        // what lies on top is asked first
        for (((part, tree), layout), cursor) in parts.zip(layout.children()).zip(cursors).rev() {
            part.as_widget_mut().update(
                tree, event, layout, cursor, renderer, clipboard, shell, viewport,
            );

            if shell.is_event_captured() {
                return;
            }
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
        self.parts
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .enumerate()
            .rev()
            .map(|(place, ((part, tree), layout))| {
                let cursor = self.cursor_for(place, cursor);

                part.as_widget()
                    .mouse_interaction(tree, layout, cursor, viewport, renderer)
            })
            .find(|interaction| *interaction != mouse::Interaction::None)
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
        let parts = self.parts.iter().zip(&tree.children).zip(layout.children());

        for (place, ((part, tree), layout)) in parts.enumerate() {
            if self.is_hidden(place) {
                continue;
            }

            part.as_widget()
                .draw(tree, renderer, theme, style, layout, cursor, viewport);
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        overlay::from_children(
            &mut self.parts,
            tree,
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message: 'a> From<Over<'a, Message>> for Element<'a, Message> {
    fn from(over: Over<'a, Message>) -> Self {
        Element::new(over)
    }
}
