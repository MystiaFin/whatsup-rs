use iced::border;
use iced::widget::{container, scrollable, text_editor, text_input};
use iced::{Background, Border, Color, Theme};

use super::{ROUND, colors};

pub fn search_field(theme: &Theme) -> container::Style {
    container::Style::default()
        .background(colors(theme).field)
        .border(border::rounded(ROUND))
}

/// Has the colour of the field around it, a see-through one is slower to draw.
pub fn search_input(theme: &Theme, _status: text_input::Status) -> text_input::Style {
    let colors = colors(theme);

    text_input::Style {
        background: Background::Color(colors.field),
        border: Border::default(),
        icon: colors.secondary,
        placeholder: colors.secondary,
        value: colors.text,
        selection: colors.accent.scale_alpha(0.4),
    }
}

pub fn composer(theme: &Theme) -> container::Style {
    container::Style::default()
        .background(colors(theme).composer)
        .border(border::rounded(26))
}

pub fn composer_input(theme: &Theme, _status: text_editor::Status) -> text_editor::Style {
    let colors = colors(theme);

    text_editor::Style {
        background: Background::Color(colors.composer),
        border: Border::default(),
        placeholder: colors.secondary,
        value: colors.text,
        selection: colors.accent.scale_alpha(0.4),
    }
}

/// The margin makes a thin one easier to grab.
pub fn scrollbar_of(width: f32) -> scrollable::Direction {
    let bar = scrollable::Scrollbar::new()
        .width(width)
        .scroller_width(width)
        .margin(1);

    scrollable::Direction::Vertical(bar)
}

pub fn scrollbar(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let colors = colors(theme);

    let is_used = matches!(
        status,
        scrollable::Status::Hovered {
            is_vertical_scrollbar_hovered: true,
            ..
        } | scrollable::Status::Dragged { .. }
    );

    let thumb = if is_used {
        colors.secondary
    } else {
        colors.scrollbar
    };

    scrollbar_in(thumb, theme, status)
}

/// Out of the way until the mouse is over the list.
pub fn hidden_scrollbar(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    if matches!(status, scrollable::Status::Active { .. }) {
        return scrollbar_in(Color::TRANSPARENT, theme, status);
    }

    scrollbar(theme, status)
}

fn scrollbar_in(thumb: Color, theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let rail = scrollable::Rail {
        background: None,
        border: Border::default(),
        scroller: scrollable::Scroller {
            background: Background::Color(thumb),
            border: border::rounded(3),
        },
    };

    scrollable::Style {
        vertical_rail: rail,
        horizontal_rail: rail,
        ..scrollable::default(theme, status)
    }
}
