use iced::border;
use iced::widget::{radio, toggler, container, scrollable, text_editor, text_input};
use iced::{Background, Border, Color, Theme};

use super::{ROUND, colors};

pub fn search_field(theme: &Theme) -> container::Style {
    container::Style::default()
        .background(colors(theme).field)
        .border(border::rounded(ROUND))
}

// Has the colour of the field around it, a see-through one is slower to draw.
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

// the whole field with its round ends, a line around it says that it takes what is typed
pub fn search_box(theme: &Theme, status: text_input::Status) -> text_input::Style {
    boxed_input(theme, status, ROUND)
}

pub fn form_input(theme: &Theme, status: text_input::Status) -> text_input::Style {
    boxed_input(theme, status, 10.0)
}

fn boxed_input(theme: &Theme, status: text_input::Status, radius: f32) -> text_input::Style {
    let colors = colors(theme);
    let is_focused = matches!(status, text_input::Status::Focused { .. });
    let line = if is_focused { colors.accent } else { colors.field };

    text_input::Style {
        border: border::rounded(radius).width(1.6).color(line),
        ..search_input(theme, status)
    }
}

// grey while it is off, as in whatsapp web
pub fn switch(theme: &Theme, status: toggler::Status) -> toggler::Style {
    let colors = colors(theme);
    let is_on = match status {
        toggler::Status::Active { is_toggled }
        | toggler::Status::Hovered { is_toggled }
        | toggler::Status::Disabled { is_toggled } => is_toggled,
    };
    let (background, line, knob) = if is_on {
        (colors.accent, colors.accent, colors.on_accent)
    } else {
        (colors.field, colors.secondary, colors.secondary)
    };

    toggler::Style {
        background: Background::Color(background),
        background_border_width: 1.0,
        background_border_color: line,
        foreground: Background::Color(knob),
        foreground_border_width: 0.0,
        foreground_border_color: iced::Color::TRANSPARENT,
        text_color: None,
        border_radius: None,
        padding_ratio: 0.2,
    }
}

// one of several
pub fn choice(theme: &Theme, status: radio::Status) -> radio::Style {
    let colors = colors(theme);
    let (radio::Status::Active { is_selected } | radio::Status::Hovered { is_selected }) = status;
    let line = if is_selected { colors.accent } else { colors.secondary };

    radio::Style {
        background: Color::TRANSPARENT.into(),
        dot_color: colors.accent,
        border_width: 2.0,
        border_color: line,
        text_color: Some(colors.text),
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

// The margin makes a thin one easier to grab.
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

// Out of the way until the mouse is over the list.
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
