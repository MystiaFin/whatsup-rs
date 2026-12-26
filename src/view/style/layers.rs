use iced::border::{self, Radius};
use iced::widget::{button, checkbox, container};
use iced::{Background, Color, Theme};

use super::{ROUND, colors};

// the colours of the window the other way round, so it stands out in both themes
pub fn toast(theme: &Theme) -> container::Style {
    let colors = colors(theme);

    container::Style::default()
        .background(colors.text)
        .color(colors.surface)
        .border(border::rounded(12))
}

// the toast has the colours of the other theme, green stands out on both
pub fn toast_button(theme: &Theme, _status: button::Status) -> button::Style {
    button::Style {
        text_color: colors(theme).accent,
        ..button::Style::default()
    }
}

// dark in both themes
pub fn hint(theme: &Theme) -> container::Style {
    container::Style::default()
        .background(colors(theme).hint)
        .border(border::rounded(5))
}

pub const POPUP_RADIUS: f32 = 14.0;

// menus and dialogs. the line keeps them apart from what lies below in the dark theme
pub fn popup(radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let colors = colors(theme);

        container::Style::default()
            .background(colors.popup)
            .color(colors.text)
            .border(border::rounded(radius).width(1).color(colors.popup_line))
    }
}

// over the window while a dialog is open
pub fn dimmed(_theme: &Theme) -> container::Style {
    container::Style::default().background(Color::BLACK.scale_alpha(0.45))
}

pub fn menu_entry(theme: &Theme, status: button::Status) -> button::Style {
    let colors = colors(theme);
    let is_lit = matches!(status, button::Status::Hovered | button::Status::Pressed);

    button::Style {
        background: is_lit.then_some(Background::Color(colors.popup_hover)),
        text_color: colors.text,
        border: border::rounded(8),
        ..button::Style::default()
    }
}

// as wide as the menu, so the first and the last one follow its round corners
pub fn menu_line(radius: Radius) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| button::Style {
        border: border::rounded(radius),
        ..menu_entry(theme, status)
    }
}

// lies over a line of a menu while the pointer is on it
pub fn red_line(radius: Radius) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        container::Style::default()
            .background(colors(theme).danger_soft)
            .border(border::rounded(radius))
    }
}

// the one i gave stays lit
pub fn emoji_button(is_mine: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let shown_status = if is_mine {
            button::Status::Hovered
        } else {
            status
        };

        button::Style {
            border: border::rounded(ROUND),
            ..menu_entry(theme, shown_status)
        }
    }
}

pub fn pill_button(theme: &Theme, status: button::Status) -> button::Style {
    filled_button(colors(theme).accent, colors(theme).on_accent, status)
}

pub fn danger_button(theme: &Theme, status: button::Status) -> button::Style {
    filled_button(colors(theme).danger, colors(theme).surface, status)
}

fn filled_button(fill: Color, text_color: Color, status: button::Status) -> button::Style {
    let is_lit = matches!(status, button::Status::Hovered | button::Status::Pressed);
    let strength = if is_lit { 0.85 } else { 1.0 };

    button::Style {
        background: Some(Background::Color(fill.scale_alpha(strength))),
        text_color,
        border: border::rounded(ROUND),
        ..button::Style::default()
    }
}

pub fn outlined_button(theme: &Theme, status: button::Status) -> button::Style {
    let colors = colors(theme);
    let is_lit = matches!(status, button::Status::Hovered | button::Status::Pressed);

    button::Style {
        background: is_lit.then_some(Background::Color(colors.popup_hover)),
        text_color: colors.accent,
        border: border::rounded(ROUND).width(1).color(colors.chip_line),
        ..button::Style::default()
    }
}

pub fn check_mark(theme: &Theme, status: checkbox::Status) -> checkbox::Style {
    let colors = colors(theme);

    let is_checked = match status {
        checkbox::Status::Active { is_checked }
        | checkbox::Status::Hovered { is_checked }
        | checkbox::Status::Disabled { is_checked } => is_checked,
    };
    let (background, line) = if is_checked {
        (colors.accent, colors.accent)
    } else {
        (Color::TRANSPARENT, colors.secondary)
    };

    checkbox::Style {
        background: Background::Color(background),
        icon_color: colors.on_accent,
        border: border::rounded(4).width(2).color(line),
        text_color: None,
    }
}

// between the header and the chat
pub fn pinned_bar(theme: &Theme, status: button::Status) -> button::Style {
    let colors = colors(theme);
    let is_lit = matches!(status, button::Status::Hovered | button::Status::Pressed);
    let fill = if is_lit { colors.row_hover } else { colors.surface };

    button::Style {
        background: Some(Background::Color(fill)),
        text_color: colors.text,
        ..button::Style::default()
    }
}

// in the strip below the viewer
pub fn thumbnail(is_open: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let colors = colors(theme);
        let is_lit = matches!(status, button::Status::Hovered | button::Status::Pressed);

        let line = if is_open {
            colors.accent
        } else if is_lit {
            colors.chip_line
        } else {
            Color::TRANSPARENT
        };

        button::Style {
            border: border::rounded(4).width(3).color(line),
            ..button::Style::default()
        }
    }
}
