use iced::widget::{container, text};
use iced::{Element, Fill};

use super::style;
use crate::app::{Message, Toast};

const WIDEST: f32 = 420.0;

pub fn view(toast: &Toast) -> Element<'_, Message> {
    let words = container(text(&toast.text).size(14))
        .max_width(WIDEST)
        .padding([12, 18])
        .style(style::toast);

    container(words)
        .center_x(Fill)
        .align_bottom(Fill)
        .padding(24)
        .into()
}
