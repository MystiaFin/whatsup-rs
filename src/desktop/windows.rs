use std::path::PathBuf;

use clipboard_win::{formats, get_clipboard};
use iced::{Task, window};

use super::Arrival;

pub struct Desktop {
    window: window::Id,
}

impl Desktop {
    // nothing for text, the field takes that itself
    pub fn paste(&self) -> Task<Arrival> {
        let files: Vec<String> = get_clipboard(formats::FileList).unwrap_or_default();

        if !files.is_empty() {
            let files = files.into_iter().map(PathBuf::from).collect();

            return Task::done(Arrival::Files(files));
        }

        let text: Result<String, _> = get_clipboard(formats::Unicode);
        let has_text = text.is_ok_and(|text| !text.is_empty());

        if has_text {
            return Task::none();
        }

        let picture: Vec<u8> = get_clipboard(formats::Bitmap).unwrap_or_default();

        if picture.is_empty() {
            return Task::none();
        }

        Task::done(Arrival::Picture(picture))
    }

    // to the front, windows asks for no permission
    pub fn raise(&self, _token: Option<String>) -> Task<Arrival> {
        window::gain_focus(self.window)
    }
}

// dropped files come as events of the window here
pub fn watch(window: window::Id) -> (Desktop { window }, Task<Arrival>) {
    (Desktop { window }, Task::none())
}
