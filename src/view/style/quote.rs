use iced::{Color, Theme};
use iced::border;
use iced::widget::container;

use super::{colors, person};

// to be seen on a green bubble and a white one, light and dark
pub const CODE_FILL: Color = Color::from_rgba(0.5, 0.5, 0.5, 0.18);

// a little darker or lighter than the bubble, whatever colour that has
pub fn quote_box(theme: &Theme) -> container::Style {
    container::Style::default()
        .background(colors(theme).text.scale_alpha(0.05))
        .border(border::rounded(6))
}

// around words that a computer understands
pub fn code_box(_theme: &Theme) -> container::Style {
    container::Style::default().background(CODE_FILL).border(border::rounded(6))
}

// beside words that repeat somebody
pub fn words_bar(theme: &Theme) -> container::Style {
    container::Style::default()
        .background(colors(theme).secondary.scale_alpha(0.5))
        .border(border::rounded(2))
}

pub fn quote_bar(name: &str) -> impl Fn(&Theme) -> container::Style + use<> {
    let name = String::from(name);

    move |theme| container::Style::default().background(person(theme, &name).1)
}
