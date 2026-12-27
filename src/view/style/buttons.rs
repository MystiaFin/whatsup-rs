use iced::border;
use iced::widget::{button, container};
use iced::{Background, Color, Theme};

use super::{PHOTO_TEXT, ROUND, colors};

// lies on a photo, so it is the same in both themes
pub fn photo_button(_theme: &Theme, status: button::Status) -> button::Style {
    let is_lit = matches!(status, button::Status::Hovered | button::Status::Pressed);
    let strength = if is_lit { 0.75 } else { 0.6 };

    button::Style {
        background: Some(Background::Color(Color::BLACK.scale_alpha(strength))),
        text_color: PHOTO_TEXT,
        border: border::rounded(ROUND),
        ..button::Style::default()
    }
}

pub fn chat_row(is_open: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let colors = colors(theme);

        let background = match status {
            _ if is_open => Some(colors.row_open),
            button::Status::Hovered | button::Status::Pressed => Some(colors.row_hover),
            _ => None,
        };

        button::Style {
            background: background.map(Background::Color),
            text_color: colors.text,
            border: border::rounded(12),
            ..button::Style::default()
        }
    }
}

// lies in the corner of a row that is hovered, and hides what is below
pub fn row_corner(theme: &Theme) -> container::Style {
    container::Style::default()
        .background(colors(theme).row_hover)
        .border(border::rounded(8))
}

pub fn chip(is_active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let colors = colors(theme);
        let shape = border::rounded(ROUND);

        if is_active {
            return button::Style {
                background: Some(Background::Color(colors.chip_active)),
                text_color: colors.chip_active_text,
                border: shape,
                ..button::Style::default()
            };
        }

        let is_lit = matches!(status, button::Status::Hovered | button::Status::Pressed);

        button::Style {
            background: is_lit.then_some(Background::Color(colors.row_hover)),
            text_color: colors.secondary,
            border: shape.color(colors.chip_line).width(1),
            ..button::Style::default()
        }
    }
}

// The part of the app that is open.
pub fn rail_button(is_open: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        if is_open {
            open_rail_button(theme)
        } else {
            round_button(theme, status)
        }
    }
}

fn open_rail_button(theme: &Theme) -> button::Style {
    button::Style {
        background: Some(Background::Color(colors(theme).rail_active)),
        border: border::rounded(ROUND),
        ..button::Style::default()
    }
}

// A word that can be clicked.
pub fn plain_button(theme: &Theme, status: button::Status) -> button::Style {
    let colors = colors(theme);

    let text_color = match status {
        button::Status::Hovered | button::Status::Pressed => colors.text,
        button::Status::Active => colors.accent,
        button::Status::Disabled => colors.secondary.scale_alpha(0.6),
    };

    button::Style {
        text_color,
        ..button::Style::default()
    }
}

// Used around photos, where any background would show as a frame.
pub fn bare_button(theme: &Theme, _status: button::Status) -> button::Style {
    button::Style {
        text_color: colors(theme).text,
        ..button::Style::default()
    }
}

// An icon that lights up in a circle.
pub fn round_button(theme: &Theme, status: button::Status) -> button::Style {
    let is_lit = matches!(status, button::Status::Hovered | button::Status::Pressed);
    let light = colors(theme).text.scale_alpha(0.1);

    button::Style {
        background: is_lit.then_some(Background::Color(light)),
        border: border::rounded(ROUND),
        ..button::Style::default()
    }
}

pub fn film_button(_theme: &Theme, status: button::Status) -> button::Style {
    let is_lit = matches!(status, button::Status::Hovered | button::Status::Pressed);

    button::Style {
        background: is_lit.then_some(Background::Color(Color::BLACK.scale_alpha(0.35))),
        text_color: Color::WHITE,
        border: border::rounded(ROUND),
        ..button::Style::default()
    }
}

// a round fill that is no louder than the page
pub fn start_button(theme: &Theme, status: button::Status) -> button::Style {
    let colors = colors(theme);

    calm_button(colors.rail_active, colors.text, status)
}

pub fn soft_button(theme: &Theme, status: button::Status) -> button::Style {
    let colors = colors(theme);

    calm_button(colors.chip_active, colors.chip_active_text, status)
}

fn calm_button(fill: Color, text_color: Color, status: button::Status) -> button::Style {
    let is_lit = matches!(status, button::Status::Hovered | button::Status::Pressed);

    button::Style {
        background: Some(Background::Color(fill.scale_alpha(if is_lit { 0.7 } else { 1.0 }))),
        text_color,
        border: border::rounded(ROUND),
        ..button::Style::default()
    }
}

// to the photo before and after
pub fn arrow_button(theme: &Theme, status: button::Status) -> button::Style {
    let strength = match status {
        button::Status::Active => 0.65,
        button::Status::Hovered | button::Status::Pressed => 0.8,
        button::Status::Disabled => 0.25,
    };

    button::Style {
        background: Some(Background::Color(colors(theme).text.scale_alpha(strength))),
        border: border::rounded(ROUND),
        ..button::Style::default()
    }
}

// around a button that is not one of iced, lit while its menu is open
pub fn round_box(is_lit: bool) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let light = colors(theme).text.scale_alpha(if is_lit { 0.06 } else { 0.0 });

        container::Style::default()
            .background(light)
            .border(border::rounded(ROUND))
    }
}

pub fn floating_button(theme: &Theme, status: button::Status) -> button::Style {
    let colors = colors(theme);

    let background = match status {
        button::Status::Hovered | button::Status::Pressed => colors.row_hover,
        _ => colors.composer,
    };

    button::Style {
        background: Some(Background::Color(background)),
        border: border::rounded(ROUND),
        ..button::Style::default()
    }
}

pub fn accent_button(theme: &Theme, status: button::Status) -> button::Style {
    let colors = colors(theme);

    let strength = match status {
        button::Status::Active => 1.0,
        button::Status::Hovered | button::Status::Pressed => 0.85,
        button::Status::Disabled => 0.35,
    };

    button::Style {
        background: Some(Background::Color(colors.accent.scale_alpha(strength))),
        text_color: colors.on_accent,
        border: border::rounded(ROUND),
        ..button::Style::default()
    }
}

// darker below the pointer, not lighter
pub fn new_chat_button(theme: &Theme, status: button::Status) -> button::Style {
    let is_lit = matches!(status, button::Status::Hovered | button::Status::Pressed);
    let accent = colors(theme).accent;
    let dark = Color {
        r: accent.r * 0.9,
        g: accent.g * 0.9,
        b: accent.b * 0.9,
        ..accent
    };

    button::Style {
        background: Some(Background::Color(if is_lit { dark } else { accent })),
        ..accent_button(theme, button::Status::Active)
    }
}

// oval, on the page about a chat
pub fn page_button(theme: &Theme, status: button::Status) -> button::Style {
    let colors = colors(theme);

    calm_button(colors.field, colors.text, status)
}

// the open one of several pages stands on a line
pub fn tab(is_open: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, _status| {
        let colors = colors(theme);

        button::Style {
            text_color: if is_open { colors.text } else { colors.secondary },
            ..button::Style::default()
        }
    }
}

// one of the digits
pub fn key(theme: &Theme, status: button::Status) -> button::Style {
    let colors = colors(theme);
    let is_lit = matches!(status, button::Status::Hovered | button::Status::Pressed);
    let fill = if is_lit { colors.rail_active } else { colors.field };

    button::Style {
        background: Some(Background::Color(fill)),
        text_color: colors.text,
        border: border::rounded(12),
        ..button::Style::default()
    }
}

// a round place for a picture
pub fn empty_picture(theme: &Theme) -> container::Style {
    container::Style::default()
        .background(colors(theme).field)
        .border(border::rounded(ROUND))
}
