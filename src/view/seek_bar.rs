use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, renderer};
use iced::border::{self, Radius};
use iced::{Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme};

use super::style::{self, Pick};

const KNOB: f32 = 12.0;
const LINE: f32 = 3.0;
const GAP_SHARE: f32 = 0.4;
const SMALLEST_BAR: f32 = 2.0;

// how far a sound or a video is, as the wave of a voice or as a line. a press goes there
pub struct SeekBar<'a, Message> {
    wave: Option<&'a [u8]>,
    // 0 to 1
    share: f32,
    height: f32,
    played: Pick,
    rest: Pick,
    knob: Pick,
    // where the pointer went, 0 to 1
    on_seek: Box<dyn Fn(f32) -> Message + 'a>,
}

pub fn seek_bar<'a, Message>(
    share: f64,
    height: f32,
    on_seek: impl Fn(f32) -> Message + 'a,
) -> SeekBar<'a, Message> {
    SeekBar {
        wave: None,
        // a file without a length would give something else
        share: if share.is_finite() { share.clamp(0.0, 1.0) as f32 } else { 0.0 },
        height,
        played: |colors| colors.accent,
        rest: |colors| colors.scrollbar,
        knob: |colors| colors.accent,
        on_seek: Box::new(on_seek),
    }
}

impl<'a, Message> SeekBar<'a, Message> {
    pub fn wave(mut self, wave: Option<&'a [u8]>) -> Self {
        self.wave = wave.filter(|wave| !wave.is_empty());

        self
    }

    pub fn colors(mut self, played: Pick, rest: Pick, knob: Pick) -> Self {
        self.played = played;
        self.rest = rest;
        self.knob = knob;

        self
    }
}

#[derive(Default)]
struct State {
    is_dragged: bool,
}

impl<Message> Widget<Message, Theme, Renderer> for SeekBar<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(self.height))
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::atomic(limits, Length::Fill, self.height)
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
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();

        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if cursor.is_over(bounds) =>
            {
                state.is_dragged = true;
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.is_dragged = false;

                return;
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.is_dragged => {}
            _ => return,
        }

        if let Some(at) = cursor.land().position() {
            let share = (at.x - bounds.x - KNOB / 2.0) / (bounds.width - KNOB);

            shell.publish((self.on_seek)(share.clamp(0.0, 1.0)));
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
        if cursor.is_over(layout.bounds()) {
            return mouse::Interaction::Pointer;
        }

        mouse::Interaction::default()
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let colors = style::colors(theme);
        let bounds = layout.bounds();
        let (played, rest) = ((self.played)(colors), (self.rest)(colors));

        // the knob stays inside at both ends
        let line = Rectangle {
            x: bounds.x + KNOB / 2.0,
            width: bounds.width - KNOB,
            ..bounds
        };
        let reached = line.x + line.width * self.share;

        if let Some(wave) = self.wave {
            draw_wave(renderer, line, wave, |x| if x < reached { played } else { rest });
        } else {
            let y = bounds.center_y() - LINE / 2.0;
            let part = |x, width| Rectangle::new(Point::new(x, y), Size::new(width, LINE));

            fill(renderer, part(line.x, line.width), rest);
            fill(renderer, part(line.x, reached - line.x), played);
        }

        let knob = Rectangle {
            x: reached - KNOB / 2.0,
            y: bounds.center_y() - KNOB / 2.0,
            width: KNOB,
            height: KNOB,
        };

        fill(renderer, knob, (self.knob)(colors));
    }
}

// also for the wave of a recording that has not ended yet
pub fn draw_wave(
    renderer: &mut Renderer,
    area: Rectangle,
    wave: &[u8],
    color_at: impl Fn(f32) -> Color,
) {
    const HIGHEST: f32 = 100.0;

    let step = area.width / wave.len() as f32;
    let width = step * (1.0 - GAP_SHARE);

    for (place, height) in wave.iter().enumerate() {
        let height = f32::max(f32::from(*height) / HIGHEST * area.height, SMALLEST_BAR);
        let bar = Rectangle {
            x: area.x + place as f32 * step,
            y: area.center_y() - height / 2.0,
            width,
            height,
        };

        fill(renderer, bar, color_at(bar.x));
    }
}

fn fill(renderer: &mut Renderer, area: Rectangle, color: Color) {
    if area.width <= 0.0 {
        return;
    }

    let shape = renderer::Quad {
        bounds: area,
        border: border::rounded(Radius::new(area.width.min(area.height) / 2.0)),
        ..renderer::Quad::default()
    };

    renderer.fill_quad(shape, color);
}

impl<'a, Message: 'a> From<SeekBar<'a, Message>> for Element<'a, Message> {
    fn from(bar: SeekBar<'a, Message>) -> Self {
        Element::new(bar)
    }
}
