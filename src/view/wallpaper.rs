use std::sync::LazyLock;

use iced::advanced::svg::{Handle, Renderer as _, Svg};
use iced::advanced::widget::Tree;
use iced::advanced::{Layout, Widget, layout, mouse, renderer};
use iced::{Element, Length, Point, Rectangle, Renderer, Size, Theme};

use super::style;

const TILE_SIDE: f32 = 640.0;

static TILE: LazyLock<Handle> =
    LazyLock::new(|| Handle::from_memory(include_bytes!("../../assets/wallpaper.svg").as_slice()));

/// Repeats one small picture, a single one for the whole window would take 25 MB and more.
pub struct Wallpaper;

impl<Message> Widget<Message, Theme, Renderer> for Wallpaper {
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
        theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let color = style::colors(theme).wallpaper;
        let columns = (bounds.width / TILE_SIDE).ceil() as u32;
        let rows = (bounds.height / TILE_SIDE).ceil() as u32;

        for row in 0..rows {
            for column in 0..columns {
                let corner = Point::new(
                    bounds.x + column as f32 * TILE_SIDE,
                    bounds.y + row as f32 * TILE_SIDE,
                );
                let tile = Rectangle::new(corner, Size::new(TILE_SIDE, TILE_SIDE));

                renderer.draw_svg(Svg::new(TILE.clone()).color(color), tile, bounds);
            }
        }
    }
}

impl<'a, Message: 'a> From<Wallpaper> for Element<'a, Message> {
    fn from(wallpaper: Wallpaper) -> Self {
        Element::new(wallpaper)
    }
}
