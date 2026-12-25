use iced::Theme;
use iced::border;
use iced::widget::container;

use super::{colors, person};

// a little darker or lighter than the bubble, whatever colour that has
pub fn quote_box(theme: &Theme) -> container::Style {
    container::Style::default()
        .background(colors(theme).text.scale_alpha(0.05))
        .border(border::rounded(6))
}

pub fn quote_bar(name: &str) -> impl Fn(&Theme) -> container::Style + use<> {
    let name = String::from(name);

    move |theme| container::Style::default().background(person(theme, &name).1)
}
