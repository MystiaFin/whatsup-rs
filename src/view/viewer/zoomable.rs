use iced::advanced::image::{Image, Renderer as _};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, renderer};
use iced::keyboard::{self, Key, key};
use iced::widget::image::Handle;
use iced::{Element, Event, Fill, Length, Point, Rectangle, Renderer, Size, Theme, Vector};

use crate::app::{Message, ViewerMessage, Zoom};

const WHEEL_STEP: f32 = 1.2;
const PIXELS_PER_STEP: f32 = 60.0;
// a hand is never quite still while it clicks
const CLICK_WANDER: f32 = 4.0;

// the open photo. the wheel and a click bring it closer, then it can be dragged, and a click
// beside it closes the viewer
pub struct Zoomable<'a> {
    // none while there is nothing to show
    picture: Option<&'a Handle>,
    // logical, as the photo would be without any fitting
    own_size: Size,
    zoom: Zoom,
}

pub fn zoomable(picture: Option<&Handle>, own_size: Size, zoom: Zoom) -> Zoomable<'_> {
    Zoomable {
        picture,
        own_size,
        zoom,
    }
}

// where the button went down, none while it is up
#[derive(Default)]
struct Press(Option<Pressed>);

#[derive(Clone, Copy)]
struct Pressed {
    at: Point,
    offset: Vector,
    is_drag: bool,
}

impl Zoomable<'_> {
    // smaller than the viewer when the photo is, never bigger
    fn fitted(&self, viewer: Size) -> Size {
        let across = viewer.width / f32::max(self.own_size.width, 1.0);
        let down = viewer.height / f32::max(self.own_size.height, 1.0);
        let scale = f32::min(f32::min(across, down), 1.0);

        self.own_size * scale
    }

    fn picture_bounds(&self, viewer: Rectangle) -> Rectangle {
        let size = self.fitted(viewer.size()) * self.zoom.scale;
        let middle = viewer.center() + self.zoom.offset;

        Rectangle::new(
            Point::new(middle.x - size.width / 2.0, middle.y - size.height / 2.0),
            size,
        )
    }

    fn change(&self, zoom: Zoom, viewer: Rectangle, shell: &mut Shell<'_, Message>) {
        let kept = zoom.kept_inside(self.fitted(viewer.size()), viewer.size());

        if kept != self.zoom {
            shell.publish(Message::Viewer(ViewerMessage::Zoom(kept)));
        }
    }

    fn drag(&self, pressed: Pressed, to: Point, viewer: Rectangle, shell: &mut Shell<'_, Message>) {
        let zoom = Zoom {
            offset: pressed.offset + (to - pressed.at),
            ..self.zoom
        };

        self.change(zoom, viewer, shell);
    }

    fn click(&self, at: Point, viewer: Rectangle, shell: &mut Shell<'_, Message>) {
        if !self.picture_bounds(viewer).contains(at) {
            shell.publish(Message::Viewer(ViewerMessage::Close));

            return;
        }

        self.change(self.zoom.toggled(at - viewer.center()), viewer, shell);
    }
}

fn read_step(event: &keyboard::Event) -> Option<ViewerMessage> {
    let keyboard::Event::KeyPressed { key, .. } = event else {
        return None;
    };

    match key {
        Key::Named(key::Named::ArrowLeft) => Some(ViewerMessage::Previous),
        Key::Named(key::Named::ArrowRight) => Some(ViewerMessage::Next),
        _ => None,
    }
}

impl Widget<Message, Theme, Renderer> for Zoomable<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Press>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Press::default())
    }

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
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let viewer = layout.bounds();
        let press = tree.state.downcast_mut::<Press>();

        match event {
            Event::Keyboard(event) => {
                if let Some(step) = read_step(event) {
                    shell.publish(Message::Viewer(step));
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let Some(pointer) = cursor.position_over(viewer) else {
                    return;
                };

                let steps = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => y / PIXELS_PER_STEP,
                };
                let zoom = self
                    .zoom
                    .scaled(WHEEL_STEP.powf(steps), pointer - viewer.center());

                self.change(zoom, viewer, shell);
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                press.0 = cursor.position_over(viewer).map(|at| Pressed {
                    at,
                    offset: self.zoom.offset,
                    is_drag: false,
                });
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                let Some(pressed) = &mut press.0 else {
                    return;
                };

                pressed.is_drag |= pressed.at.distance(*position) > CLICK_WANDER;

                if pressed.is_drag && self.zoom.is_close() {
                    self.drag(*pressed, *position, viewer, shell);
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some(pressed) = press.0.take()
                    && !pressed.is_drag
                {
                    self.click(pressed.at, viewer, shell);
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let press = tree.state.downcast_ref::<Press>();
        let is_over = cursor.is_over(layout.bounds())
            && cursor.is_over(self.picture_bounds(layout.bounds()));

        if !is_over || self.picture.is_none() {
            return mouse::Interaction::None;
        }

        match press.0 {
            Some(pressed) if pressed.is_drag => mouse::Interaction::Grabbing,
            _ if self.zoom.is_close() => mouse::Interaction::ZoomOut,
            _ => mouse::Interaction::ZoomIn,
        }
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let Some(picture) = self.picture else {
            return;
        };

        let viewer = layout.bounds();

        // a close photo is bigger than its place
        renderer.with_layer(viewer, |renderer| {
            renderer.draw_image(Image::new(picture), self.picture_bounds(viewer), viewer);
        });
    }
}

impl<'a> From<Zoomable<'a>> for Element<'a, Message> {
    fn from(zoomable: Zoomable<'a>) -> Self {
        Element::new(zoomable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEWER: Rectangle = Rectangle {
        x: 100.0,
        y: 50.0,
        width: 800.0,
        height: 400.0,
    };

    #[test]
    fn a_photo_is_shown_whole_and_not_blown_up() {
        let wide = zoomable(None, Size::new(1600.0, 400.0), Zoom::default());
        assert_eq!(wide.fitted(VIEWER.size()), Size::new(800.0, 200.0));

        let small = zoomable(None, Size::new(80.0, 40.0), Zoom::default());
        let bounds = small.picture_bounds(VIEWER);
        assert_eq!(bounds.size(), Size::new(80.0, 40.0));
        assert_eq!(bounds.center(), VIEWER.center());
    }

    #[test]
    fn a_click_beside_the_photo_closes_and_on_it_brings_it_closer() {
        let photo = zoomable(None, Size::new(80.0, 40.0), Zoom::default());
        let mut messages = Vec::new();
        let mut shell = Shell::new(&mut messages);

        photo.click(Point::new(120.0, 60.0), VIEWER, &mut shell);
        photo.click(VIEWER.center(), VIEWER, &mut shell);

        assert!(matches!(
            messages[..],
            [
                Message::Viewer(ViewerMessage::Close),
                Message::Viewer(ViewerMessage::Zoom(_)),
            ]
        ));
    }
}
