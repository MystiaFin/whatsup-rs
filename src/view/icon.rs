use iced::widget::svg::{Handle, Svg};

use super::style::{self, Pick};

/// Drawn for this app. The colour in the file does not matter, the theme replaces it.
macro_rules! outline {
    ($box:literal, $shapes:literal) => {
        concat!(
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='",
            $box,
            "' fill='none' stroke='#000' stroke-width='1.8' ",
            "stroke-linecap='round' stroke-linejoin='round'>",
            $shapes,
            "</svg>"
        )
    };
}

#[derive(Debug, Clone, Copy)]
pub enum Icon {
    Blocked,
    Clip,
    Clock,
    Failed,
    Group,
    Photo,
    Send,
    Sticker,
    TailIn,
    TailOut,
    Tick,
    Ticks,
}

impl Icon {
    fn source(self) -> &'static str {
        match self {
            Icon::Blocked => outline!(
                "0 0 24 24",
                "<circle cx='12' cy='12' r='8.5'/><path d='M6 6l12 12'/>"
            ),
            Icon::Clip => outline!(
                "0 0 24 24",
                "<path d='M17.5 8v8.5a5.5 5.5 0 0 1-11 0V6.7a3.7 3.7 0 0 1 7.4 0
                 V16a1.9 1.9 0 0 1-3.8 0V8.2'/>"
            ),
            Icon::Clock => outline!(
                "0 0 16 11",
                "<g stroke-width='1.2'><circle cx='10' cy='5.5' r='4.5'/>
                 <path d='M10 3v2.7h2'/></g>"
            ),
            Icon::Failed => outline!(
                "0 0 16 11",
                "<g stroke-width='1.2'><circle cx='10' cy='5.5' r='4.7'/>
                 <path d='M10 3v3M10 8v.1'/></g>"
            ),
            Icon::Group => outline!(
                "0 0 24 24",
                "<g fill='#000' stroke-width='1'><circle cx='9' cy='8.5' r='3'/>
                 <path d='M3 18v-1.5c0-2.3 3-3.5 6-3.5s6 1.2 6 3.5V18z'/></g>
                 <path d='M15 5.5a3.3 3.3 0 0 1 0 6M17.5 14c2 .5 3.5 1.5 3.5 3v1'/>"
            ),
            Icon::Photo => outline!(
                "0 0 24 24",
                "<rect x='4' y='4' width='16' height='16' rx='2'/>
                 <path d='M7 16.5l3.2-4.3 2.3 2.8 1.8-2.2 2.7 3.7z'/>"
            ),
            Icon::Send => outline!("0 0 24 24", "<path d='M5 12h13.5M12.5 6l6 6-6 6'/>"),
            Icon::Sticker => outline!(
                "0 0 24 24",
                "<path d='M12 20H8a4 4 0 0 1-4-4V8a4 4 0 0 1 4-4h8a4 4 0 0 1 4 4v4z'/>
                 <path d='M12 20v-4a4 4 0 0 1 4-4h4'/>"
            ),
            Icon::TailIn => {
                "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 9 13'>
                 <path d='M9 0v12H8L.7 2.3Q-.5 0 2 0z'/></svg>"
            }
            Icon::TailOut => {
                "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 9 13'>
                 <path d='M0 0v12h1l7.3-9.7Q9.5 0 7 0z'/></svg>"
            }
            Icon::Tick => outline!(
                "0 0 16 11",
                "<path stroke-width='1.4' d='M5 6l2.8 3L14 1.8'/>"
            ),
            Icon::Ticks => outline!(
                "0 0 16 11",
                "<path stroke-width='1.4' d='M1 6l2.8 3L10 1.8M7.5 8.4l.6.6 6.2-7.2'/>"
            ),
        }
    }

    pub fn draw<'a>(self, width: f32, height: f32, pick: Pick) -> Svg<'a> {
        Svg::new(Handle::from_memory(self.source().as_bytes()))
            .width(width)
            .height(height)
            .style(style::icon(pick))
    }
}

pub fn icon<'a>(icon: Icon, size: f32, pick: Pick) -> Svg<'a> {
    icon.draw(size, size, pick)
}
