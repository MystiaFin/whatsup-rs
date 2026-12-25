use iced::advanced::widget::Tree;
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer};
use iced::{Element, Event, Fill, Length, Rectangle, Renderer, Size, Theme, window};

/// Tells on every frame whether the place it lies on can be seen.
/// iced's `sensor` remembers what it told, and the list of messages moves that memory
/// to another message when new ones arrive.
pub struct Presence<F> {
    tell: F,
}

/// `tell` gets true for visible, and returns a message only when something has to change.
pub fn presence<F>(tell: F) -> Presence<F> {
    Presence { tell }
}

impl<Message, F> Widget<Message, Theme, Renderer> for Presence<F>
where
    F: Fn(bool) -> Option<Message>,
{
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

    fn update(
        &mut self,
        _tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if !matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
            return;
        }

        let is_visible = layout.bounds().intersects(viewport);

        if let Some(message) = (self.tell)(is_visible) {
            shell.publish(message);
        }
    }

    fn draw(
        &self,
        _tree: &Tree,
        _renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
    }
}

impl<'a, Message, F> From<Presence<F>> for Element<'a, Message>
where
    Message: 'a,
    F: Fn(bool) -> Option<Message> + 'a,
{
    fn from(presence: Presence<F>) -> Self {
        Element::new(presence)
    }
}
