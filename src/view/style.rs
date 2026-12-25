use iced::border::{self, Radius};
use iced::theme::Palette;
use iced::widget::{button, container, text_editor, text_input};
use iced::{Background, Border, Color, Theme, color};

pub const MUTED: Color = color!(0x8c9196);
pub const ACCENT: Color = color!(0x5fb38a);

const BACKGROUND: Color = color!(0x15181b);
const SIDEBAR: Color = color!(0x1b1f23);
const RAISED: Color = color!(0x262b30);
const TEXT: Color = color!(0xe4e6e8);
const MY_BUBBLE: Color = color!(0x23483a);

const BUBBLE_RADIUS: f32 = 12.0;

const AVATAR_COLORS: [Color; 6] = [
    color!(0x4f7a94),
    color!(0x8a5f7d),
    color!(0x8c6d45),
    color!(0x5d7d52),
    color!(0x6c65a0),
    color!(0x94584f),
];

pub fn theme<State>(_state: &State) -> Theme {
    Theme::custom(
        "wa-iced",
        Palette {
            background: BACKGROUND,
            text: TEXT,
            primary: ACCENT,
            success: ACCENT,
            warning: color!(0xd9a65c),
            danger: color!(0xd9706c),
        },
    )
}

pub fn sidebar(_theme: &Theme) -> container::Style {
    container::Style::default().background(SIDEBAR)
}

pub fn raised(_theme: &Theme) -> container::Style {
    container::Style::default().background(RAISED)
}

/// Dark-on-light with a margin, phone cameras struggle with inverted codes.
pub fn qr_frame(_theme: &Theme) -> container::Style {
    container::Style::default()
        .background(Color::WHITE)
        .border(border::rounded(12))
}

pub fn qr_colors(_theme: &Theme) -> iced::widget::qr_code::Style {
    iced::widget::qr_code::Style {
        cell: Color::BLACK,
        background: Color::WHITE,
    }
}

pub fn avatar(name: &str) -> impl Fn(&Theme) -> container::Style + use<> {
    let sum: usize = name.bytes().map(usize::from).sum();
    let color = AVATAR_COLORS[sum % AVATAR_COLORS.len()];

    move |_theme| {
        container::Style::default()
            .background(color)
            .color(Color::WHITE)
            .border(border::rounded(100))
    }
}

pub fn badge(_theme: &Theme) -> container::Style {
    container::Style::default()
        .background(ACCENT)
        .color(BACKGROUND)
        .border(border::rounded(100))
}

pub fn bubble(from_me: bool) -> impl Fn(&Theme) -> container::Style {
    move |_theme| {
        let background = if from_me { MY_BUBBLE } else { RAISED };

        // the tight corner points at the side the message came from
        let radius = if from_me {
            Radius::new(BUBBLE_RADIUS).bottom_right(3)
        } else {
            Radius::new(BUBBLE_RADIUS).bottom_left(3)
        };

        container::Style::default()
            .background(background)
            .border(Border::default().rounded(radius))
    }
}

pub fn chat_row(is_open: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let background = match status {
            _ if is_open => Some(RAISED),
            button::Status::Hovered | button::Status::Pressed => Some(RAISED.scale_alpha(0.5)),
            _ => None,
        };

        button::Style {
            background: background.map(Background::Color),
            text_color: TEXT,
            border: border::rounded(8),
            ..button::Style::default()
        }
    }
}

pub fn plain_button(_theme: &Theme, status: button::Status) -> button::Style {
    let text_color = match status {
        button::Status::Hovered | button::Status::Pressed => TEXT,
        button::Status::Active => ACCENT,
        button::Status::Disabled => MUTED.scale_alpha(0.6),
    };

    button::Style {
        text_color,
        ..button::Style::default()
    }
}

/// Used around photos, where any background would show as a frame.
pub fn bare_button(_theme: &Theme, _status: button::Status) -> button::Style {
    button::Style::default()
}

pub fn accent_button(_theme: &Theme, status: button::Status) -> button::Style {
    let strength = match status {
        button::Status::Active => 1.0,
        button::Status::Hovered | button::Status::Pressed => 0.85,
        button::Status::Disabled => 0.35,
    };

    button::Style {
        background: Some(Background::Color(ACCENT.scale_alpha(strength))),
        text_color: BACKGROUND,
        border: border::rounded(8),
        ..button::Style::default()
    }
}

pub fn search(theme: &Theme, status: text_input::Status) -> text_input::Style {
    text_input::Style {
        background: Background::Color(BACKGROUND),
        border: border::rounded(8),
        ..text_input::default(theme, status)
    }
}

pub fn composer(theme: &Theme, status: text_editor::Status) -> text_editor::Style {
    text_editor::Style {
        background: Background::Color(RAISED),
        border: border::rounded(8),
        ..text_editor::default(theme, status)
    }
}
