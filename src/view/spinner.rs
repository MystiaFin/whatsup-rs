use std::f32::consts::TAU;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use iced::advanced::widget::Tree;
use iced::advanced::{Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, renderer};
use iced::{Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, border, window};

use super::style::Pick;
use super::style;

const DOTS: u32 = 8;
// slow enough to cost nothing
const STEP: Duration = Duration::from_millis(100);

// a ring of dots, turns by itself while it can be seen
pub struct Spinner {
    side: f32,
    color: Pick,
}

pub fn spinner(side: f32, color: Pick) -> Spinner {
    Spinner { side, color }
}

impl<Message> Widget<Message, Theme, Renderer> for Spinner {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.side), Length::Fixed(self.side))
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        _limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(Size::new(self.side, self.side))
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
        if let Event::Window(window::Event::RedrawRequested(now)) = event
            && layout.bounds().intersects(viewport)
        {
            shell.request_redraw_at(*now + STEP);
        }
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();

        if !bounds.intersects(viewport) {
            return;
        }

        let color = (self.color)(style::colors(theme));
        let dot_size = self.side / 6.0;
        let radius = (self.side - dot_size) / 2.0;
        let first_dot = current_step();

        for dot in 0..DOTS {
            let angle = TAU * dot as f32 / DOTS as f32;
            let center = bounds.center();
            let corner = Point::new(
                center.x + angle.cos() * radius - dot_size / 2.0,
                center.y + angle.sin() * radius - dot_size / 2.0,
            );

            // the last one of the row is the brightest
            let place = (dot + DOTS - first_dot) % DOTS;
            let strength = (place + 1) as f32 / DOTS as f32;

            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle::new(corner, Size::new(dot_size, dot_size)),
                    border: border::rounded(dot_size / 2.0),
                    ..renderer::Quad::default()
                },
                color.scale_alpha(strength),
            );
        }
    }
}

// the same for all of them, so none has to remember where it is
fn current_step() -> u32 {
    let since_start = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();

    (since_start.as_millis() / STEP.as_millis() % u128::from(DOTS)) as u32
}

impl<'a, Message: 'a> From<Spinner> for Element<'a, Message> {
    fn from(spinner: Spinner) -> Self {
        Element::new(spinner)
    }
}
