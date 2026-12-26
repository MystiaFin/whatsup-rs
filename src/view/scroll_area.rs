use iced::advanced::widget::operation::{Operation, Scrollable};
use iced::advanced::widget::{Id, Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector, window};

use crate::app::{Message, ScrollPlace};

// far less than a pixel of any screen
const NUDGE: f32 = 0.001;

type OnMove<'a> = Box<dyn Fn(ScrollPlace) -> Option<Message> + 'a>;

/*
 * around a scrollable list. two things cost far too much without it:
 *
 * the renderer looks for what is different and paints each small thing where it was and where it
 * is now. while a list moves that is all of it, in dozens of places that overlap. when the area
 * of a list is a different one it paints the area once, so the area changes by next to nothing
 *
 * iced builds the whole view again after each message, so the app only hears of a move when it
 * has something to do
 *
 * and places inside a list count from its first line, but a menu needs its place in the window
 */
pub struct ScrollArea<'a> {
    list: Element<'a, Message>,
    on_move: OnMove<'a>,
}

pub fn scroll_area<'a>(list: impl Into<Element<'a, Message>>) -> ScrollArea<'a> {
    ScrollArea {
        list: list.into(),
        on_move: Box::new(|_| None),
    }
}

impl<'a> ScrollArea<'a> {
    pub fn on_move(mut self, on_move: impl Fn(ScrollPlace) -> Option<Message> + 'a) -> Self {
        self.on_move = Box::new(on_move);

        self
    }
}

#[derive(Default)]
struct State {
    // none until the first frame
    seen: Option<Position>,
    moves: usize,
}

// the area of the list, all that is in it and how far that is moved
#[derive(Clone, Copy, PartialEq)]
struct Position {
    area: Rectangle,
    content: Size,
    offset: Vector,
}

impl Position {
    fn place(&self) -> ScrollPlace {
        let hidden = f32::max(self.content.height - self.area.height, 0.0);

        ScrollPlace {
            from_start: self.offset.y,
            from_end: hidden - self.offset.y,
        }
    }
}

// asks only the outermost list
#[derive(Default)]
struct ReadPosition(Option<Position>);

impl Operation for ReadPosition {
    fn traverse(&mut self, _operate: &mut dyn FnMut(&mut dyn Operation)) {}

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        area: Rectangle,
        content: Rectangle,
        offset: Vector,
        _state: &mut dyn Scrollable,
    ) {
        self.0 = Some(Position {
            area,
            content: content.size(),
            offset,
        });
    }
}

impl ScrollArea<'_> {
    fn notice_move(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        shell: &mut Shell<'_, Message>,
    ) {
        let mut reader = ReadPosition::default();

        self.list
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, &mut reader);

        let state = tree.state.downcast_mut::<State>();

        if state.seen == reader.0 {
            return;
        }

        state.seen = reader.0;
        state.moves += 1;

        if let Some(message) = reader.0.and_then(|position| (self.on_move)(position.place())) {
            shell.publish(message);
        }
    }
}

impl Widget<Message, Theme, Renderer> for ScrollArea<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.list)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.list));
    }

    fn size(&self) -> Size<Length> {
        self.list.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.list
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.list
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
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
        let mut messages = Vec::new();
        let mut inner_shell = Shell::new(&mut messages);

        if shell.is_event_captured() {
            inner_shell.capture_event();
        }

        self.list.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            &mut inner_shell,
            viewport,
        );

        let seen = tree.state.downcast_ref::<State>().seen;
        let offset = seen.map_or(Vector::ZERO, |position| position.offset);

        shell.merge(inner_shell, |message| message.moved_by(offset * -1.0));

        if matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
            self.notice_move(tree, layout, renderer, shell);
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
        self.list
            .as_widget()
            .mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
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
        let Some(mut area) = layout.bounds().intersection(viewport) else {
            return;
        };

        // the window has two pictures, so a frame is compared with one of the two before it
        let moves = tree.state.downcast_ref::<State>().moves;
        area.width -= (moves % 3) as f32 * NUDGE;

        self.list
            .as_widget()
            .draw(&tree.children[0], renderer, theme, style, layout, cursor, &area);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.list
            .as_widget_mut()
            .overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

impl<'a> From<ScrollArea<'a>> for Element<'a, Message> {
    fn from(area: ScrollArea<'a>) -> Self {
        Element::new(area)
    }
}
