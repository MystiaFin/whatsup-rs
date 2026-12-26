use iced::theme::Mode;
use iced::{Subscription, Task, Theme, system};

use super::{App, Message};
use crate::store::{Store, THEME};
use crate::view::style;
use crate::view::wallpaper::Pattern;

#[derive(Debug, Clone)]
pub enum AppearanceMessage {
    System(Mode),
    Switch,
    // none follows the desktop
    Choose(Option<Mode>),
    Rescaled(f32),
    Drawn(Pattern),
}

pub struct Appearance {
    // none follows the desktop
    chosen: Option<Mode>,
    system: Mode,
    // pixels of the screen per logical one
    pub scale: f32,
    // none until it is drawn in the colours of the theme
    pub wallpaper: Option<Pattern>,
}

impl Appearance {
    pub fn load(store: &Store) -> Self {
        let chosen = match store.setting(THEME) {
            Ok(name) => name.as_deref().and_then(read_theme),
            Err(error) => {
                log::error!("failed to read the theme: {error}");

                None
            }
        };

        Self {
            chosen,
            system: Mode::None,
            scale: 1.0,
            wallpaper: None,
        }
    }
}

fn read_theme(name: &str) -> Option<Mode> {
    match name {
        "light" => Some(Mode::Light),
        "dark" => Some(Mode::Dark),
        _ => None,
    }
}

// a change can get lost on its way through iced, so it is also asked for
pub fn ask_for_theme() -> Task<Message> {
    system::theme().map(|mode| Message::Appearance(AppearanceMessage::System(mode)))
}

pub fn watch_theme() -> Subscription<Message> {
    system::theme_changes().map(|mode| Message::Appearance(AppearanceMessage::System(mode)))
}

impl App {
    pub(super) fn update_appearance(&mut self, message: AppearanceMessage) -> Task<Message> {
        match message {
            AppearanceMessage::System(mode) => {
                self.appearance.system = mode;

                return self.draw_wallpaper();
            }
            AppearanceMessage::Switch => {
                let other = if self.is_dark() { Mode::Light } else { Mode::Dark };
                self.choose_theme(Some(other));

                return self.draw_wallpaper();
            }
            AppearanceMessage::Choose(theme) => {
                self.choose_theme(theme);

                return self.draw_wallpaper();
            }
            AppearanceMessage::Rescaled(scale) => {
                self.appearance.scale = scale;
                // they come back with the right number of pixels
                self.photos.clear();

                return self.draw_wallpaper();
            }
            AppearanceMessage::Drawn(pattern) => {
                // the theme can be a different one by now
                if pattern.fits(self.is_dark(), self.appearance.scale) {
                    self.appearance.wallpaper = Some(pattern);
                }
            }
        }

        Task::none()
    }

    pub fn theme(&self) -> Theme {
        style::theme(self.is_dark())
    }

    // Dark unless the user or the desktop says otherwise.
    pub fn is_dark(&self) -> bool {
        self.appearance.chosen.unwrap_or(self.appearance.system) != Mode::Light
    }

    pub fn chosen_theme(&self) -> Option<Mode> {
        self.appearance.chosen
    }

    fn choose_theme(&mut self, theme: Option<Mode>) {
        self.appearance.chosen = theme;

        let name = match theme {
            Some(Mode::Light) => "light",
            Some(Mode::Dark) => "dark",
            Some(Mode::None) | None => "system",
        };

        if let Err(error) = self.store.set_setting(THEME, name) {
            self.show_failure("Could not save the theme", error);
        }
    }

    fn draw_wallpaper(&mut self) -> Task<Message> {
        let (is_dark, scale) = (self.is_dark(), self.appearance.scale);

        let fits = |pattern: &Pattern| pattern.fits(is_dark, scale);

        if self.appearance.wallpaper.as_ref().is_some_and(fits) {
            return Task::none();
        }

        self.appearance.wallpaper = None;

        let draw = async move {
            tokio::task::spawn_blocking(move || Pattern::draw(is_dark, scale))
                .await
                .ok()
        };

        Task::future(draw).and_then(|pattern| Task::done(Message::Appearance(AppearanceMessage::Drawn(pattern))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::sync::Arc;

    #[test]
    fn chosen_theme_wins_and_is_there_after_a_restart() {
        let store = Arc::new(Store::open(Path::new(":memory:")).unwrap());

        // the task that comes with the app would connect, nothing here runs it
        let (mut app, _) = App::new(store.clone());
        assert!(app.is_dark());

        let _ = app.update(Message::Appearance(AppearanceMessage::System(Mode::Light)));
        assert!(!app.is_dark());

        let _ = app.update(Message::Appearance(AppearanceMessage::Switch));
        assert!(app.is_dark());

        store.clear().unwrap();
        let (mut app, _) = App::new(store);
        let _ = app.update(Message::Appearance(AppearanceMessage::System(Mode::Light)));
        assert!(app.is_dark());
    }
}
