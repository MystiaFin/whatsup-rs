use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, renderer};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme};

// keeps its place, but is only there while the pointer is in the same row
pub struct RowHover<'a, Message> {
    content: Element<'a, Message>,
}

pub fn on_row_hover<'a, Message>(
    content: impl Into<Element<'a, Message>>,
) -> RowHover<'a, Message> {
    RowHover {
        content: content.into(),
    }
}

#[derive(Default)]
struct WasShown(bool);

fn is_in_row(bounds: Rectangle, cursor: mouse::Cursor, viewport: &Rectangle) -> bool {
    let row = Rectangle {
        x: viewport.x,
        width: viewport.width,
        ..bounds
    };

    row.intersection(viewport)
        .is_some_and(|visible_row| cursor.is_over(visible_row))
}

impl<Message> Widget<Message, Theme, Renderer> for RowHover<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<WasShown>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(WasShown::default())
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
        let content = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);

        layout::Node::with_children(content.size(), vec![content])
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
        let is_shown = is_in_row(layout.bounds(), cursor, viewport);
        let was_shown = tree.state.downcast_mut::<WasShown>();

        if was_shown.0 != is_shown {
            was_shown.0 = is_shown;
            shell.request_redraw();
        }

        if !is_shown {
            return;
        }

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
        if !is_in_row(layout.bounds(), cursor, viewport) {
            return mouse::Interaction::None;
        }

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
        let Some(visible) = layout.bounds().intersection(viewport) else {
            return;
        };

        if !is_in_row(layout.bounds(), cursor, viewport) {
            return;
        }

        // without a layer the words of a message would show through. there is only one row
        renderer.with_layer(visible, |renderer| {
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
        });
    }
}

impl<'a, Message: 'a> From<RowHover<'a, Message>> for Element<'a, Message> {
    fn from(hover: RowHover<'a, Message>) -> Self {
        Element::new(hover)
    }
}
