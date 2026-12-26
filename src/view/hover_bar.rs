use std::time::{Duration, Instant};

use iced::advanced::widget::operation::{Operation, Scrollable};
use iced::advanced::widget::{Id, Tree, tree};
use iced::advanced::{
    Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, overlay, renderer,
};
use iced::{
    Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector, window,
};

// a bubble has to be under the pointer twice in a row, so nothing flickers on the way past it
const CHECK_PAUSE: Duration = Duration::from_millis(45);
// the wheel is still turning
const SCROLL_PAUSE: Duration = Duration::from_millis(250);
// over the edge of the bubble, the pointer finds no gap between them
const OVERLAP: f32 = 3.0;

// what floats above the bubble under the pointer
pub struct Bar<'a, Message> {
    pub bubble: Id,
    // its right edge is level with the bubble, not its left one
    pub is_right: bool,
    pub content: Element<'a, Message>,
}

/*
 * around the list of messages. looks where the pointer rests, tells when that is another
 * bubble, and puts the bar there. the bar belongs to the bubble as long as the pointer is on it
 */
pub struct HoverArea<'a, Message> {
    // the list, then the content of the bar if there is one
    parts: Vec<Element<'a, Message>>,
    bar_place: Option<(Id, bool)>,
    is_watching: bool,
    on_change: fn(Option<Id>) -> Message,
}

pub fn hover_area<'a, Message>(
    list: impl Into<Element<'a, Message>>,
    bar: Option<Bar<'a, Message>>,
    is_watching: bool,
    on_change: fn(Option<Id>) -> Message,
) -> HoverArea<'a, Message> {
    let mut parts = vec![list.into()];
    let mut bar_place = None;

    if let Some(bar) = bar {
        parts.push(bar.content);
        bar_place = Some((bar.bubble, bar.is_right));
    }

    HoverArea {
        parts,
        bar_place,
        is_watching,
        on_change,
    }
}

#[derive(Default)]
struct State {
    // the app heard of this one
    told: Option<Id>,
    // under the pointer at the last look
    candidate: Option<Id>,
    next_check: Option<Instant>,
    // something in the list is being dragged, like the place in a voice message
    is_pressed: bool,
    // where the bubble with the bar was at the last layout
    bubble: Option<Rectangle>,
}

impl State {
    // true when the app has to hear of it
    fn look(&mut self, target: Option<Id>, now: Instant) -> bool {
        self.next_check = None;

        if target == self.told {
            self.candidate = target;

            return false;
        }

        // leaving shows at once, only a new bubble has to wait
        if target.is_some() && target != self.candidate {
            self.candidate = target;
            self.next_check = Some(now + CHECK_PAUSE);

            return false;
        }

        self.candidate.clone_from(&target);
        self.told = target;

        true
    }

    // the pointer moves all the time, the first move decides when to look
    fn check_soon(&mut self, now: Instant) -> Instant {
        *self.next_check.get_or_insert(now + CHECK_PAUSE)
    }
}

enum Wanted {
    At(Point),
    Named(Id),
}

// the innermost thing with a name that fits
struct Find {
    wanted: Wanted,
    scrolled: Vector,
    found: Option<(Id, Rectangle)>,
}

impl Operation for Find {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        let Some(id) = id else {
            return;
        };

        let bounds = bounds - self.scrolled;
        let fits = match &self.wanted {
            Wanted::At(point) => bounds.contains(*point),
            Wanted::Named(name) => name == id,
        };

        if fits {
            self.found = Some((id.clone(), bounds));
        }
    }

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        _bounds: Rectangle,
        _content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        self.scrolled = translation;
    }
}

fn place_bar(area: Size, bubble: Rectangle, bar: Size, is_right: bool) -> Point {
    let x = if is_right {
        bubble.x + bubble.width - bar.width
    } else {
        bubble.x
    };
    let above = bubble.y - bar.height + OVERLAP;
    let below = bubble.y + bubble.height - OVERLAP;

    // at the upper edge it would hide all of a small bubble, with what can be pressed there
    let is_small = bubble.height < bar.height * 2.0;
    let y = if above < 0.0 && is_small { below } else { above };

    Point::new(
        x.min(area.width - bar.width).max(0.0),
        y.min(area.height - bar.height).max(0.0),
    )
}

impl<Message> HoverArea<'_, Message> {
    fn find(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        wanted: Wanted,
    ) -> Option<(Id, Rectangle)> {
        let mut find = Find {
            wanted,
            scrolled: Vector::ZERO,
            found: None,
        };

        self.parts[0]
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, &mut find);

        find.found
    }

    // the bubble the pointer belongs to
    fn target(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
    ) -> Option<Id> {
        let pointer = cursor.position_over(layout.bounds())?;

        if let Some((bubble, _)) = &self.bar_place
            && is_on_bar(layout, cursor)
        {
            return Some(bubble.clone());
        }

        let list = layout.children().next()?;

        self.find(tree, list, renderer, Wanted::At(pointer))
            .map(|(bubble, _)| bubble)
    }

    // a new message can move the list while the bar is there
    fn has_moved(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer) -> bool {
        let Some((bubble, _)) = self.bar_place.clone() else {
            return false;
        };
        let Some(list) = layout.children().next() else {
            return false;
        };

        let start = layout.position() - Point::ORIGIN;
        let found = self.find(tree, list, renderer, Wanted::Named(bubble));

        found.map(|(_, bounds)| bounds - start) != tree.state.downcast_ref::<State>().bubble
    }

    fn watch(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        shell: &mut Shell<'_, Message>,
    ) {
        if !self.is_watching {
            *tree.state.downcast_mut() = State::default();

            return;
        }

        // the app took it away for something else, it can come back
        if self.bar_place.is_none() {
            tree.state.downcast_mut::<State>().told = None;
        }

        match event {
            Event::Mouse(mouse::Event::ButtonPressed(_)) => {
                tree.state.downcast_mut::<State>().is_pressed = true;
            }
            Event::Mouse(
                mouse::Event::CursorMoved { .. }
                | mouse::Event::CursorLeft
                | mouse::Event::ButtonReleased(_),
            ) => {
                let state = tree.state.downcast_mut::<State>();

                if matches!(event, Event::Mouse(mouse::Event::ButtonReleased(_))) {
                    state.is_pressed = false;
                }

                shell.request_redraw_at(state.check_soon(Instant::now()));
            }
            Event::Mouse(mouse::Event::WheelScrolled { .. }) if cursor.is_over(layout.bounds()) => {
                let now = Instant::now();
                let state = tree.state.downcast_mut::<State>();
                state.next_check = Some(now + SCROLL_PAUSE);
                state.candidate = None;
                shell.request_redraw_at(now + SCROLL_PAUSE);

                if state.told.take().is_some() {
                    shell.publish((self.on_change)(None));
                }
            }
            Event::Window(window::Event::RedrawRequested(now)) => {
                self.look_again(tree, *now, layout, cursor, renderer, shell);
            }
            _ => {}
        }
    }

    fn look_again(
        &mut self,
        tree: &mut Tree,
        now: Instant,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        shell: &mut Shell<'_, Message>,
    ) {
        if self.has_moved(tree, layout, renderer) {
            shell.invalidate_layout();
        }

        let state = tree.state.downcast_ref::<State>();

        // letting go asks for the next look
        let Some(check) = state.next_check.filter(|_| !state.is_pressed) else {
            return;
        };

        // a frame that comes earlier takes the place of the one asked for
        if check > now {
            shell.request_redraw_at(check);

            return;
        }

        let target = self.target(tree, layout, cursor, renderer);
        let state = tree.state.downcast_mut::<State>();

        if state.look(target.clone(), now) {
            shell.publish((self.on_change)(target));
        }

        if let Some(next_check) = state.next_check {
            shell.request_redraw_at(next_check);
        }
    }
}

fn is_on_bar(layout: Layout<'_>, cursor: mouse::Cursor) -> bool {
    layout
        .children()
        .nth(1)
        .is_some_and(|bar| cursor.is_over(bar.bounds()))
}

// the bar hides what lies below it from the pointer
fn cursor_for_list(layout: Layout<'_>, cursor: mouse::Cursor) -> mouse::Cursor {
    if is_on_bar(layout, cursor) {
        cursor.levitate()
    } else {
        cursor
    }
}

impl<Message> Widget<Message, Theme, Renderer> for HoverArea<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        self.parts.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.parts);
    }

    fn size(&self) -> Size<Length> {
        self.parts[0].as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let list = self.parts[0]
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        let size = list.size();

        let Some((bubble, is_right)) = self.bar_place.clone() else {
            return layout::Node::with_children(size, vec![list]);
        };

        let found = self.find(tree, Layout::new(&list), renderer, Wanted::Named(bubble));
        let bounds = found.map(|(_, bounds)| bounds);
        tree.state.downcast_mut::<State>().bubble = bounds;

        let bar = self.parts[1].as_widget_mut().layout(
            &mut tree.children[1],
            renderer,
            &layout::Limits::new(Size::ZERO, size),
        );
        let place = place_bar(size, bounds.unwrap_or_default(), bar.size(), is_right);

        layout::Node::with_children(size, vec![list, bar.move_to(place)])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        for ((part, tree), layout) in self
            .parts
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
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
        self.watch(tree, event, layout, cursor, renderer, shell);

        let is_wheel = matches!(event, Event::Mouse(mouse::Event::WheelScrolled { .. }));
        // turning the wheel on the bar moves the list too
        let list_cursor = if is_wheel {
            cursor
        } else {
            cursor_for_list(layout, cursor)
        };
        let parts = self.parts.iter_mut().zip(&mut tree.children);

        for (place, ((part, tree), layout)) in parts.zip(layout.children()).enumerate().rev() {
            let cursor = if place == 0 { list_cursor } else { cursor };

            part.as_widget_mut().update(
                tree, event, layout, cursor, renderer, clipboard, shell, viewport,
            );

            if shell.is_event_captured() {
                return;
            }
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
        let place = usize::from(is_on_bar(layout, cursor));
        let Some(part_layout) = layout.children().nth(place) else {
            return mouse::Interaction::None;
        };

        self.parts[place].as_widget().mouse_interaction(
            &tree.children[place],
            part_layout,
            cursor,
            viewport,
            renderer,
        )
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
        let list_cursor = cursor_for_list(layout, cursor);
        let mut layouts = layout.children();

        if let Some(list) = layouts.next() {
            self.parts[0].as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                list,
                list_cursor,
                viewport,
            );
        }

        let (Some(bar), Some(area)) = (layouts.next(), layout.bounds().intersection(viewport))
        else {
            return;
        };

        renderer.with_layer(area, |renderer| {
            self.parts[1].as_widget().draw(
                &tree.children[1],
                renderer,
                theme,
                style,
                bar,
                cursor,
                &area,
            );
        });
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        overlay::from_children(
            &mut self.parts,
            tree,
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message: 'a> From<HoverArea<'a, Message>> for Element<'a, Message> {
    fn from(area: HoverArea<'a, Message>) -> Self {
        Element::new(area)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bubble_has_to_be_met_twice() {
        let now = Instant::now();
        let mut state = State::default();
        let first = || Some(Id::new("first"));
        let second = || Some(Id::new("second"));

        assert!(!state.look(first(), now));
        assert!(!state.look(second(), now));
        assert!(state.next_check.is_some());
        assert!(state.look(second(), now));

        // it stays as long as the pointer does, and a neighbour has to wait
        assert!(!state.look(second(), now));
        assert!(!state.look(first(), now));
        assert_eq!(state.told, second());

        assert!(state.look(None, now));
        assert!(!state.look(None, now));
        assert!(state.next_check.is_none());
    }

    #[test]
    fn the_bar_stays_inside_the_chat() {
        let area = Size::new(600.0, 400.0);
        let bar = Size::new(293.0, 37.0);
        let bubble = |x, y| Rectangle::new(Point::new(x, y), Size::new(100.0, 30.0));

        assert_eq!(place_bar(area, bubble(450.0, 200.0), bar, true), Point::new(257.0, 166.0));
        assert_eq!(place_bar(area, bubble(50.0, 200.0), bar, false), Point::new(50.0, 166.0));

        // at the edges, and in a chat that is too narrow
        assert_eq!(place_bar(area, bubble(20.0, 10.0), bar, true), Point::new(0.0, 37.0));
        let tall = Rectangle::new(Point::new(20.0, 10.0), Size::new(100.0, 300.0));
        assert_eq!(place_bar(area, tall, bar, true), Point::new(0.0, 0.0));
        assert_eq!(place_bar(area, bubble(500.0, 200.0), bar, false).x, 307.0);
        assert_eq!(place_bar(Size::new(200.0, 400.0), bubble(9.0, 90.0), bar, false).x, 0.0);
    }
}
