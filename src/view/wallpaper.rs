use iced::advanced::image::{FilterMethod, Handle, Image, Renderer as _};
use iced::advanced::renderer::Headless;
use iced::advanced::svg::{self, Renderer as _, Svg};
use iced::advanced::widget::Tree;
use iced::advanced::{Layout, Renderer as _, Widget, layout, mouse, renderer};
use iced::{Element, Length, Pixels, Point, Rectangle, Renderer, Size, Theme};

use super::style;

static DRAWING: &[u8] = include_bytes!("../../assets/wallpaper.svg");

const DRAWING_SIDE: f32 = 640.0;
/// Pieces per side. The renderer pays for a whole picture even when it shows a corner of it,
/// so a sticker that moves would cost as much as the whole window with a single big one.
const PIECES: u32 = 8;

/// The drawing in the colours of a theme, drawn once and kept as pixels.
#[derive(Debug, Clone)]
pub struct Pattern {
    /// row by row
    pieces: Vec<Handle>,
    /// pixels of the screen
    side: u32,
    scale: f32,
    is_dark: bool,
}

impl Pattern {
    /// Takes about a tenth of a second.
    pub fn draw(is_dark: bool, scale: f32) -> Self {
        let side = (DRAWING_SIDE * scale / PIECES as f32).round().max(1.0) as u32;
        let whole = side * PIECES;
        let theme = style::theme(is_dark);
        let colors = style::colors(&theme);

        let area = Rectangle::with_size(Size::new(whole as f32, whole as f32));
        let drawing = Svg::new(svg::Handle::from_memory(DRAWING)).color(colors.wallpaper);

        let mut renderer = Renderer::new(style::FONT, Pixels(16.0));
        renderer.reset(area);
        renderer.draw_svg(drawing, area, area);

        let pixels = renderer.screenshot(Size::new(whole, whole), 1.0, colors.chat);
        let mut pieces = Vec::new();

        for row in 0..PIECES {
            for column in 0..PIECES {
                pieces.push(cut(&pixels, whole, column * side, row * side, side));
            }
        }

        Self {
            pieces,
            side,
            scale,
            is_dark,
        }
    }

    pub fn fits(&self, is_dark: bool, scale: f32) -> bool {
        self.is_dark == is_dark && self.scale == scale
    }

    /// The logical size that comes out as whole pixels. Anything else would be scaled,
    /// which is slow and blurs the lines.
    fn logical_side(&self) -> f32 {
        let side = self.side as f32;
        let about = side / self.scale;

        [about, about.next_up(), about.next_down()]
            .into_iter()
            .find(|logical| logical / side * self.scale == 1.0)
            .unwrap_or(about)
    }

    fn fill(&self, renderer: &mut Renderer, bounds: Rectangle) {
        let scale = self.scale;
        let left = (bounds.x * scale).floor();
        let top = (bounds.y * scale).floor();
        let side = self.side as f32;
        let logical_side = self.logical_side();

        let columns = (bounds.width * scale / side).ceil() as u32 + 1;
        let rows = (bounds.height * scale / side).ceil() as u32 + 1;

        for row in 0..rows {
            for column in 0..columns {
                // the renderer rounds down, half a pixel keeps it from landing one too low
                let corner = Point::new(
                    (left + column as f32 * side + 0.5) / scale,
                    (top + row as f32 * side + 0.5) / scale,
                );
                let place = Rectangle::new(corner, Size::new(logical_side, logical_side));

                if !place.intersects(&bounds) {
                    continue;
                }

                let index = (row % PIECES) * PIECES + column % PIECES;
                let piece = Image::new(self.pieces[index as usize].clone())
                    .filter_method(FilterMethod::Nearest);

                renderer.draw_image(piece, place, bounds);
            }
        }
    }
}

fn cut(pixels: &[u8], whole: u32, left: u32, top: u32, side: u32) -> Handle {
    let mut piece = Vec::with_capacity((side * side * 4) as usize);

    for row in top..top + side {
        let start = ((row * whole + left) * 4) as usize;
        let end = start + (side * 4) as usize;

        piece.extend_from_slice(&pixels[start..end]);
    }

    Handle::from_rgba(side, side, piece)
}

/// Fills its place with the pattern.
pub struct Wallpaper<'a> {
    pattern: &'a Pattern,
}

pub fn wallpaper(pattern: &Pattern) -> Wallpaper<'_> {
    Wallpaper { pattern }
}

impl<Message> Widget<Message, Theme, Renderer> for Wallpaper<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.max())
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
        let bounds = layout.bounds();

        // the renderer cuts a picture off at the edge of its layer, not at the area it is given
        renderer.with_layer(bounds, |renderer| self.pattern.fill(renderer, bounds));
    }
}

impl<'a, Message: 'a> From<Wallpaper<'a>> for Element<'a, Message> {
    fn from(wallpaper: Wallpaper<'a>) -> Self {
        Element::new(wallpaper)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::Color;

    #[test]
    fn the_pattern_stays_in_its_place() {
        let pattern = Pattern::draw(true, 1.0);
        let theme = style::theme(true);
        let window = Size::new(200, 100);
        let node = layout::Node::new(Size::new(100.0, 100.0));

        let mut renderer = Renderer::new(style::FONT, Pixels(16.0));
        renderer.reset(Rectangle::with_size(Size::new(200.0, 100.0)));

        Widget::<(), Theme, Renderer>::draw(
            &wallpaper(&pattern),
            &Tree::empty(),
            &mut renderer,
            &theme,
            &renderer::Style::default(),
            Layout::new(&node),
            mouse::Cursor::Unavailable,
            &Rectangle::INFINITE,
        );

        let red = Color::from_rgb8(255, 0, 0);
        let pixels = renderer.screenshot(window, 1.0, red);
        let is_red = |x: usize| pixels[(50 * 200 + x) * 4] == 255;

        assert!(!is_red(99));
        assert!(is_red(100));
    }
}
