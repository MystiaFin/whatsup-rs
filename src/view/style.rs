mod buttons;
mod fields;
mod layers;
mod quote;

pub use buttons::{
    accent_button, key, new_chat_button, row_corner, bare_button, chat_row, chip, empty_picture, floating_button, photo_button, plain_button,
    arrow_button, film_button, page_button, rail_button, tab, soft_button, start_button, round_box, round_button,
};
pub use fields::{
    choice, composer, composer_input, form_input, hidden_scrollbar, scrollbar, scrollbar_of, search_field,
    search_box, search_input, switch,
};
pub use layers::{
    POPUP_RADIUS,
    check_mark, danger_button, dimmed, emoji_button, hint, menu_entry, menu_line, outlined_button, pill_button,
    pinned_bar, popup, red_line, thumbnail, toast, toast_button,
};
pub use quote::{CODE_FILL, code_box, quote_bar, quote_box, words_bar};

use iced::border::{self, Radius};
use iced::font::{Font, Weight};
use iced::theme::Palette;
use iced::widget::{container, qr_code, svg, text};
use iced::gradient::Linear;
use iced::{Border, Color, Radians, Theme, color};

// what WhatsApp Web uses on linux, another sans-serif takes over when it is missing
pub const FONT: Font = Font::with_name("Roboto");
pub const MEDIUM: Font = Font {
    weight: Weight::Medium,
    ..FONT
};
pub const BOLD: Font = Font {
    weight: Weight::Bold,
    ..FONT
};
pub const ITALIC: Font = Font {
    style: iced::font::Style::Italic,
    ..FONT
};

// for text that only holds a place
pub const INVISIBLE: Color = Color::TRANSPARENT;

const ROUND: f32 = 100.0;
const BUBBLE_RADIUS: f32 = 7.5;

// Every colour of the app. Both themes fill in all of it.
pub struct Colors {
    pub surface: Color,
    pub rail: Color,
    pub rail_active: Color,
    pub rail_line: Color,
    pub list_line: Color,
    pub field: Color,
    pub row_open: Color,
    pub row_hover: Color,

    pub chat: Color,
    pub wallpaper: Color,
    pub bubble_in: Color,
    pub bubble_out: Color,
    pub composer: Color,
    pub date_chip: Color,
    pub date_text: Color,

    pub title: Color,
    pub text: Color,
    pub secondary: Color,
    pub time_in: Color,
    pub time_out: Color,
    pub shadow: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub read: Color,
    pub link: Color,
    pub danger: Color,
    // behind something red
    pub danger_soft: Color,
    pub scrollbar: Color,

    pub hint: Color,
    pub hint_keys: Color,
    pub popup: Color,
    pub popup_line: Color,
    pub popup_hover: Color,

    pub chip_active: Color,
    pub chip_active_text: Color,
    pub chip_line: Color,

    // fill and letter of the round placeholders, the letter colour also names people in groups
    pub people: [(Color, Color); 8],
}

const DARK: Colors = Colors {
    surface: color!(0x161717),
    rail: color!(0x1d1f1f),
    rail_active: color!(0x343636),
    rail_line: color!(0x343636),
    list_line: color!(0x2e2f2f),
    field: color!(0x2e2f2f),
    row_open: color!(0x2e2f2f),
    row_hover: color!(0x242626),

    chat: color!(0x161717),
    wallpaper: color!(0x252626),
    bubble_in: color!(0x242626),
    bubble_out: color!(0x144d37),
    composer: color!(0x242626),
    date_chip: color!(0x1d1f1f),
    date_text: color!(0xa5a5a5),

    title: color!(0xffffff),
    text: color!(0xfafafa),
    secondary: color!(0xa2a2a2),
    time_in: color!(0xa7a8a8),
    time_out: color!(0xa1b8af),
    shadow: Color::TRANSPARENT,
    accent: color!(0x21c063),
    on_accent: color!(0x0a0a0a),
    read: color!(0x53bdeb),
    link: color!(0x53bdeb),
    danger: color!(0xf15c6d),
    danger_soft: color!(0x3a1a22),
    scrollbar: color!(0x3b3c3c),

    hint: color!(0x3b3c3c),
    hint_keys: color!(0xa7a8a8),
    popup: color!(0x1d1f1f),
    popup_line: color!(0x343636),
    popup_hover: color!(0x2e2f2f),

    chip_active: color!(0x103529),
    chip_active_text: color!(0xd9fdd3),
    chip_line: color!(0x2e2f2f),

    people: [
        (color!(0x092c3d), color!(0x53bdeb)),
        (color!(0x362c1f), color!(0xffd279)),
        (color!(0x321622), color!(0xfb5061)),
        (color!(0x103529), color!(0x42c795)),
        (color!(0x2a2145), color!(0xa791ff)),
        (color!(0x3a2114), color!(0xfa8f5b)),
        (color!(0x36183a), color!(0xe58bf0)),
        (color!(0x0c3336), color!(0x3fc7cf)),
    ],
};

const LIGHT: Colors = Colors {
    surface: color!(0xffffff),
    rail: color!(0xf7f5f3),
    rail_active: color!(0xefecea),
    rail_line: color!(0xdedcda),
    list_line: color!(0xdedcda),
    field: color!(0xf6f5f4),
    row_open: color!(0xf6f5f4),
    row_hover: color!(0xfaf9f8),

    chat: color!(0xf5f1eb),
    wallpaper: color!(0xeee6dd),
    bubble_in: color!(0xffffff),
    bubble_out: color!(0xd9fdd3),
    composer: color!(0xffffff),
    date_chip: color!(0xffffff),
    date_text: color!(0x666565),

    title: color!(0x1daa61),
    text: color!(0x0a0a0a),
    secondary: color!(0x666666),
    time_in: color!(0x666666),
    time_out: color!(0x576554),
    // black at 12% on the chat, mixed here because a see-through fill is slow to draw
    shadow: color!(0xd8d4cf),
    accent: color!(0x1daa61),
    on_accent: color!(0xffffff),
    read: color!(0x007bfc),
    link: color!(0x027eb5),
    danger: color!(0xea0038),
    danger_soft: color!(0xfde5eb),
    scrollbar: color!(0xc4c1bc),

    hint: color!(0x242626),
    hint_keys: color!(0xa7a8a8),
    popup: color!(0xffffff),
    popup_line: color!(0xffffff),
    popup_hover: color!(0xf6f5f4),

    chip_active: color!(0xd9fdd3),
    chip_active_text: color!(0x15603e),
    chip_line: color!(0xcccccc),

    people: [
        (color!(0xcaecfa), color!(0x0a6ea4)),
        (color!(0xfff0d4), color!(0x9d6c2c)),
        (color!(0xfbd8dc), color!(0xb80531)),
        (color!(0xd3f3e4), color!(0x15603e)),
        (color!(0xe6e0ff), color!(0x5b3fd0)),
        (color!(0xfee4d6), color!(0xb04a12)),
        (color!(0xf8def9), color!(0x9b2fa8)),
        (color!(0xd0f1f2), color!(0x0b6f76)),
    ],
};

// Shows on top of a photo, so it is the same in both themes.
const PHOTO_TEXT: Color = Color::WHITE;

pub fn theme(is_dark: bool) -> Theme {
    let (name, colors) = if is_dark {
        ("whatsup-rs dark", &DARK)
    } else {
        ("whatsup-rs light", &LIGHT)
    };

    Theme::custom(
        name,
        Palette {
            background: colors.surface,
            text: colors.text,
            primary: colors.accent,
            success: colors.accent,
            warning: colors.danger,
            danger: colors.danger,
        },
    )
}

pub fn colors(theme: &Theme) -> &'static Colors {
    if theme.extended_palette().is_dark {
        &DARK
    } else {
        &LIGHT
    }
}

// Points at one colour, the theme is only known while drawing.
pub type Pick = fn(&Colors) -> Color;

pub fn ink(pick: Pick) -> impl Fn(&Theme) -> text::Style {
    move |theme| text::Style {
        color: Some(pick(colors(theme))),
    }
}

pub fn icon(pick: Pick) -> impl Fn(&Theme, svg::Status) -> svg::Style {
    move |theme, _status| svg::Style {
        color: Some(pick(colors(theme))),
    }
}

pub fn fill(pick: Pick) -> impl Fn(&Theme) -> container::Style {
    move |theme| container::Style::default().background(pick(colors(theme)))
}

// Dark-on-light with a margin, phone cameras struggle with inverted codes.
pub fn qr_frame(_theme: &Theme) -> container::Style {
    container::Style::default()
        .background(Color::WHITE)
        .border(border::rounded(12))
}

pub fn qr_colors(_theme: &Theme) -> qr_code::Style {
    qr_code::Style {
        cell: Color::BLACK,
        background: Color::WHITE,
    }
}

fn person(theme: &Theme, name: &str) -> (Color, Color) {
    let people = &colors(theme).people;
    let sum: usize = name.bytes().map(usize::from).sum();

    people[sum % people.len()]
}

pub fn avatar(name: &str) -> impl Fn(&Theme) -> container::Style + use<> {
    let name = String::from(name);

    move |theme| {
        let (fill, letter) = person(theme, &name);

        container::Style::default()
            .background(fill)
            .color(letter)
            .border(border::rounded(ROUND))
    }
}

pub fn avatar_icon(name: &str) -> impl Fn(&Theme, svg::Status) -> svg::Style + use<> {
    let name = String::from(name);

    move |theme, _status| svg::Style {
        color: Some(person(theme, &name).1),
    }
}

pub fn person_name(name: &str) -> impl Fn(&Theme) -> text::Style + use<> {
    let name = String::from(name);

    move |theme| text::Style {
        color: Some(person(theme, &name).1),
    }
}

pub fn badge(theme: &Theme) -> container::Style {
    let colors = colors(theme);

    container::Style::default()
        .background(colors.accent)
        .color(colors.on_accent)
        .border(border::rounded(ROUND))
}

// the same on both sides, a green one is hard to see on the light chat
pub fn reaction_pill(theme: &Theme) -> container::Style {
    let colors = colors(theme);

    container::Style::default()
        .background(colors.bubble_in)
        .border(border::rounded(ROUND).width(1).color(colors.chip_line))
}

// Lies behind a bubble and sticks out below it.
pub fn shadow(theme: &Theme) -> container::Style {
    let color = colors(theme).shadow;

    if color.a == 0.0 {
        return container::Style::default();
    }

    container::Style::default()
        .background(color)
        .border(border::rounded(BUBBLE_RADIUS))
}

// The corner next to the tail is square.
pub fn bubble(from_me: bool, has_tail: bool) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let radius = match (has_tail, from_me) {
            (false, _) => Radius::new(BUBBLE_RADIUS),
            (true, true) => Radius::new(BUBBLE_RADIUS).top_right(0),
            (true, false) => Radius::new(BUBBLE_RADIUS).top_left(0),
        };

        container::Style::default()
            .background(bubble_color(from_me)(colors(theme)))
            .border(Border::default().rounded(radius))
    }
}

pub fn bubble_color(from_me: bool) -> Pick {
    if from_me {
        |colors| colors.bubble_out
    } else {
        |colors| colors.bubble_in
    }
}

pub fn time_color(from_me: bool) -> Pick {
    if from_me {
        |colors| colors.time_out
    } else {
        |colors| colors.time_in
    }
}

// Behind the whole row of a message a search led to.
pub fn found(theme: &Theme) -> container::Style {
    container::Style::default().background(colors(theme).accent.scale_alpha(0.2))
}

pub fn date_chip(theme: &Theme) -> container::Style {
    let colors = colors(theme);

    container::Style::default()
        .background(colors.date_chip)
        .color(colors.date_text)
        .border(border::rounded(BUBBLE_RADIUS))
}

// Box of a photo that is not here yet.
pub fn photo_box(theme: &Theme) -> container::Style {
    container::Style::default()
        .background(colors(theme).text.scale_alpha(0.08))
        .border(border::rounded(6))
}

// the length of a video, on top of its picture
pub fn recording_dot(theme: &Theme) -> container::Style {
    fill(|colors| colors.danger)(theme).border(border::rounded(ROUND))
}

// in the middle of a video
pub fn play_sign(theme: &Theme) -> container::Style {
    photo_mark(theme).border(border::rounded(ROUND))
}

pub fn photo_mark(_theme: &Theme) -> container::Style {
    container::Style::default()
        .background(Color::BLACK.scale_alpha(0.55))
        .color(PHOTO_TEXT)
        .border(border::rounded(10))
}

// behind the phone in the bubble of a call
pub fn call_sign(theme: &Theme) -> container::Style {
    container::Style::default()
        .background(colors(theme).text.scale_alpha(0.07))
        .border(border::rounded(ROUND))
}

// behind what stands at the lower end of a small picture
pub fn tile_fade(theme: &Theme) -> container::Style {
    film_shade(theme)
        .color(PHOTO_TEXT)
        .border(border::rounded(border::bottom(6)))
}

// the part of a video that is still to come
pub fn film_line(_colors: &Colors) -> Color {
    PHOTO_TEXT.scale_alpha(0.4)
}

pub fn start_card(theme: &Theme) -> container::Style {
    container::Style::default()
        .background(colors(theme).surface)
        .border(border::rounded(28))
}

// the same surface, only a line around it
pub fn outlined_card(theme: &Theme) -> container::Style {
    container::Style::default().border(border::rounded(18).width(1).color(colors(theme).list_line))
}

// tells something above a list
pub fn hint_line(theme: &Theme) -> container::Style {
    container::Style::default()
        .background(colors(theme).chip_active)
        .border(border::rounded(16))
}

// behind the controls of a video, so they can be seen on any picture
pub fn film_shade(_theme: &Theme) -> container::Style {
    let shade = Linear::new(Radians::PI)
        .add_stop(0.0, Color::TRANSPARENT)
        .add_stop(1.0, Color::BLACK.scale_alpha(0.6));

    container::Style::default().background(shade)
}

// over my own picture while the pointer is on it
pub fn picture_shade(_theme: &Theme) -> container::Style {
    container::Style::default()
        .background(Color::BLACK.scale_alpha(0.5))
        .border(border::rounded(ROUND))
}

pub fn photo_text(_colors: &Colors) -> Color {
    PHOTO_TEXT
}
