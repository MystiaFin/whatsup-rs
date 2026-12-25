use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer};
use iced::{Element, Event, Length, Rectangle, Renderer, Shrink, Size, Theme, Vector};

// two things below each other, the upper one gets as wide as the lower one. a column can only
// do that when the lower one is the wider of the two
pub struct Stretched<'a, Message> {
    // the upper one first
    parts: [Element<'a, Message>; 2],
}

pub fn stretched<'a, Message>(
    upper: impl Into<Element<'a, Message>>,
    lower: impl Into<Element<'a, Message>>,
) -> Stretched<'a, Message> {
    Stretched {
        parts: [upper.into(), lower.into()],
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Stretched<'_, Message> {
    fn children(&self) -> Vec<Tree> {
        self.parts.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.parts);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Shrink, Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let [upper, lower] = &mut self.parts;
        let loose = limits.loose();

        let lower_node = lower
            .as_widget_mut()
            .layout(&mut tree.children[1], renderer, &loose);
        let wide = loose.min_width(lower_node.size().width);
        let upper_node = upper
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, &wide);

        let upper_size = upper_node.size();
        let width = f32::max(upper_size.width, lower_node.size().width);
        let size = Size::new(width, upper_size.height + lower_node.size().height);
        let lower_node = lower_node.translate(Vector::new(0.0, upper_size.height));

        layout::Node::with_children(size, vec![upper_node, lower_node])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let parts = self.parts.iter_mut().zip(&mut tree.children);

        for ((part, tree), layout) in parts.zip(layout.children()) {
            part.as_widget_mut()
                .operate(tree, layout, renderer, operation);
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
        let parts = self.parts.iter_mut().zip(&mut tree.children);

        for ((part, tree), layout) in parts.zip(layout.children()) {
            part.as_widget_mut().update(
                tree, event, layout, cursor, renderer, clipboard, shell, viewport,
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
        let parts = self.parts.iter().zip(&tree.children);

        parts
            .zip(layout.children())
            .map(|((part, tree), layout)| {
                part.as_widget()
                    .mouse_interaction(tree, layout, cursor, viewport, renderer)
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
        for ((part, tree), layout) in self.parts.iter().zip(&tree.children).zip(layout.children()) {
            part.as_widget()
                .draw(tree, renderer, theme, style, layout, cursor, viewport);
        }
    }
}

impl<'a, Message: 'a> From<Stretched<'a, Message>> for Element<'a, Message> {
    fn from(stretched: Stretched<'a, Message>) -> Self {
        Element::new(stretched)
    }
}
