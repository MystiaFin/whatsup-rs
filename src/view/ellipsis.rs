use std::borrow::Cow;

use iced::advanced::text::{
    Alignment, Hit, LineHeight, Paragraph as _, Renderer as _, Shaping, Text, Wrapping,
};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Layout, Widget, layout, mouse, renderer};
use iced::alignment::Vertical;
use iced::widget::text::{self, StyleFn};
use iced::{Element, Font, Length, Pixels, Point, Rectangle, Renderer, Size, Theme};

use super::style::{self, Pick};

pub type Paragraph = <Renderer as iced::advanced::text::Renderer>::Paragraph;

/// One line of text that ends in "…" when it does not fit, iced cannot do that itself.
pub struct Ellipsis<'a> {
    line: Cow<'a, str>,
    size: f32,
    font: Font,
    width: Length,
    style: StyleFn<'a, Theme>,
}

pub fn ellipsis<'a>(content: impl Into<Cow<'a, str>>, size: f32, pick: Pick) -> Ellipsis<'a> {
    let line = match content.into() {
        Cow::Borrowed(text) => Cow::Borrowed(first_line(text)),
        Cow::Owned(text) => Cow::Owned(first_line(&text).to_string()),
    };

    Ellipsis {
        line,
        size,
        font: style::FONT,
        width: Length::Fill,
        style: Box::new(style::ink(pick)),
    }
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or_default()
}

impl<'a> Ellipsis<'a> {
    pub fn font(mut self, font: Font) -> Self {
        self.font = font;
        self
    }

    pub fn style(mut self, style: impl Fn(&Theme) -> text::Style + 'a) -> Self {
        self.style = Box::new(style);
        self
    }

    /// Takes the room of the text instead of all there is.
    pub fn shrink(mut self) -> Self {
        self.width = Length::Shrink;
        self
    }
}

#[derive(Default)]
struct State {
    line: String,
    font: Font,
    width: f32,
    paragraph: Paragraph,
}

pub fn measure(content: &str, size: f32, font: Font) -> Paragraph {
    Paragraph::with_text(Text {
        content,
        bounds: Size::INFINITE,
        size: Pixels(size),
        line_height: LineHeight::default(),
        font,
        // the other choices leave right-to-left text at the end of the endless line
        align_x: Alignment::Default,
        align_y: Vertical::Top,
        shaping: Shaping::Advanced,
        wrapping: Wrapping::None,
    })
}

fn shorten(line: &str, size: f32, font: Font, width: f32) -> Paragraph {
    let whole = measure(line, size, font);

    if whole.min_width() <= width {
        return whole;
    }

    let middle = whole.min_height() / 2.0;
    let index_at = |x: f32| {
        whole
            .hit_test(Point::new(x, middle))
            .map_or(0, Hit::cursor)
    };

    let room = (width - measure("…", size, font).min_width()).max(0.0);
    let is_right_to_left = index_at(0.0) > index_at(whole.min_width());

    let end = if is_right_to_left {
        index_at(whole.min_width() - room)
    } else {
        index_at(room)
    };

    // the hit is a byte offset
    let mut end = line.floor_char_boundary(end);

    loop {
        let short = measure(&format!("{}…", line[..end].trim_end()), size, font);

        if end == 0 || short.min_width() <= width {
            return short;
        }

        end = line.floor_char_boundary(end - 1);
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Ellipsis<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(self.width, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let state = tree.state.downcast_mut::<State>();
        let width = limits.max().width;

        let is_same = state.line == self.line && state.width == width && state.font == self.font;

        if !is_same {
            state.paragraph = shorten(&self.line, self.size, self.font, width);
            state.line = self.line.to_string();
            state.width = width;
            state.font = self.font;
        }

        // an empty line keeps its height, so rows do not jump
        let height = LineHeight::default().to_absolute(Pixels(self.size));
        let size = Size::new(state.paragraph.min_width(), height.0);

        layout::Node::new(limits.resolve(self.width, Length::Shrink, size))
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        defaults: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let color = (self.style)(theme).color.unwrap_or(defaults.text_color);

        renderer.fill_paragraph(&state.paragraph, layout.position(), color, *viewport);
    }
}

impl<'a, Message: 'a> From<Ellipsis<'a>> for Element<'a, Message> {
    fn from(ellipsis: Ellipsis<'a>) -> Self {
        Element::new(ellipsis)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lines_are_cut_to_the_width() {
        let lines = [
            "a rather long group name that never fits",
            "👨‍👩‍👧‍👦👩🏽‍🚀🇮🇩👨‍👩‍👧‍👦👩🏽‍🚀🇮🇩👨‍👩‍👧‍👦👩🏽‍🚀🇮🇩",
            "これは長いグループの名前です、とても長い",
            "هذا اسم مجموعة طويل جدا ولا يتسع له المكان",
        ];

        for line in lines {
            let whole = measure(line, 16.0, style::FONT).min_width();

            for width in [0.0, 5.0, 40.0, 90.0, 120.0] {
                let short = shorten(line, 16.0, style::FONT, width);

                assert!(short.min_width() < whole, "{line}");
                assert!(width < 20.0 || short.min_width() <= width, "{line} at {width}");
                assert!(width < 90.0 || short.min_width() > width / 2.0, "{line} at {width}");
            }
        }
    }

    #[test]
    fn short_lines_stay_whole() {
        let whole = measure("Budi", 16.0, style::FONT).min_width();

        assert_eq!(shorten("Budi", 16.0, style::FONT, whole).min_width(), whole);
        assert_eq!(first_line("one\ntwo"), "one");
    }
}
