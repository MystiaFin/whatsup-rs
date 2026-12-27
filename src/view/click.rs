use iced::advanced::widget::Tree;
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer};
use iced::{Element, Event, Fill, Length, Point, Rectangle, Renderer, Size, Theme};

// invisible, lies over something and tells where it was clicked. iced's own widgets do not
// say where, and a menu has to open there
pub struct ClickArea<F> {
    button: mouse::Button,
    place: Place,
    // what lies below gets the click too
    lets_through: bool,
    on_click: F,
}

enum Place {
    Pointer,
    LowerLeft,
    LowerRight,
    UpperLeft,
}

// a menu that belongs to a button opens below it
pub fn on_press<F>(on_click: F) -> ClickArea<F> {
    ClickArea {
        button: mouse::Button::Left,
        place: Place::LowerLeft,
        lets_through: false,
        on_click,
    }
}

// for a menu that stands on its button
pub fn on_press_above<F>(on_click: F) -> ClickArea<F> {
    ClickArea {
        place: Place::UpperLeft,
        ..on_press(on_click)
    }
}

// for a menu whose right edge is level with the one of its button
pub fn on_press_right<F>(on_click: F) -> ClickArea<F> {
    ClickArea {
        place: Place::LowerRight,
        ..on_press(on_click)
    }
}

// only tells where it was
pub fn watch_press<F>(on_click: F) -> ClickArea<F> {
    ClickArea {
        place: Place::Pointer,
        lets_through: true,
        ..on_press(on_click)
    }
}

// a menu for a thing opens at the pointer
pub fn on_right_press<F>(on_click: F) -> ClickArea<F> {
    ClickArea {
        button: mouse::Button::Right,
        place: Place::Pointer,
        lets_through: false,
        on_click,
    }
}

impl<Message, F> Widget<Message, Theme, Renderer> for ClickArea<F>
where
    F: Fn(Point) -> Message,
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
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let Event::Mouse(mouse::Event::ButtonPressed(pressed)) = event else {
            return;
        };

        let bounds = layout.bounds();

        if *pressed != self.button || !cursor.is_over(*viewport) {
            return;
        }

        let Some(pointer) = cursor.position_over(bounds) else {
            return;
        };

        let place = match self.place {
            Place::Pointer => pointer,
            Place::UpperLeft => bounds.position(),
            Place::LowerLeft => Point::new(bounds.x, bounds.y + bounds.height),
            Place::LowerRight => Point::new(bounds.x + bounds.width, bounds.y + bounds.height),
        };

        shell.publish((self.on_click)(place));

        if !self.lets_through {
            shell.capture_event();
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if self.button == mouse::Button::Left && !self.lets_through && cursor.is_over(layout.bounds()) {
            return mouse::Interaction::Pointer;
        }

        mouse::Interaction::None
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

impl<'a, Message, F> From<ClickArea<F>> for Element<'a, Message>
where
    Message: 'a,
    F: Fn(Point) -> Message + 'a,
{
    fn from(area: ClickArea<F>) -> Self {
        Element::new(area)
    }
}
