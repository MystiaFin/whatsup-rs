use iced::border;
use iced::widget::container;
use iced::Theme;

use super::colors;

// the colours of the window the other way round, so it stands out in both themes
pub fn toast(theme: &Theme) -> container::Style {
    let colors = colors(theme);

    container::Style::default()
        .background(colors.text)
        .color(colors.surface)
        .border(border::rounded(12))
}
