use iced::keyboard::{self, Key, Modifiers, key};
use iced::{Event, Task, window};

use super::appearance::{AppearanceMessage, ask_for_theme};
use super::{App, Message, SearchMessage};
use crate::arrivals::Arrival;
use crate::whatsapp::Command;

impl App {
    pub(super) fn handle_window(&mut self, event: window::Event) -> Task<Message> {
        match event {
            window::Event::Focused => {
                self.window_is_focused = true;
                self.announce_presence();

                return Task::batch([ask_for_theme(), self.mark_open_chat_read()]);
            }
            window::Event::Unfocused => {
                self.window_is_focused = false;
                self.announce_presence();
            }
            window::Event::Opened { size, .. } => {
                self.window_width = size.width;

                // only a change is reported, not what it is at the start
                let scale = window::latest()
                    .and_then(window::scale_factor)
                    .map(|scale| Message::Appearance(AppearanceMessage::Rescaled(scale)));
                let id = window::latest().and_then(|id| Task::done(Message::WindowOpened(id)));

                return Task::batch([scale, id]);
            }
            window::Event::Resized(size) => self.window_width = size.width,
            window::Event::Rescaled(scale) => return Task::done(Message::Appearance(AppearanceMessage::Rescaled(scale))),
            window::Event::CloseRequested => {
                // whatsapp answers with Closed once its state is saved
                let was_asked = self.command(Command::Quit);

                if !was_asked {
                    return self.exit();
                }
            }
            // wayland tells about these in arrivals.rs
            window::Event::FileHovered(_) => self.files_are_hovered = true,
            window::Event::FilesHoveredLeft => self.files_are_hovered = false,
            window::Event::FileDropped(path) => {
                return self.receive_arrival(Arrival::Files(vec![path]));
            }
            _ => {}
        }

        Task::none()
    }
}

// what the app wants to know of everything that happens to its window
pub fn read_event(event: &Event) -> Option<Message> {
    match event {
        Event::Window(
            event @ (window::Event::CloseRequested
            | window::Event::Focused
            | window::Event::Unfocused
            | window::Event::Opened { .. }
            | window::Event::Resized(_)
            | window::Event::Rescaled(_)
            | window::Event::FileHovered(_)
            | window::Event::FilesHoveredLeft
            | window::Event::FileDropped(_)),
        ) => Some(Message::Window(event.clone())),
        Event::Keyboard(event) => read_shortcut(event),
        _ => None,
    }
}

fn read_shortcut(event: &keyboard::Event) -> Option<Message> {
    if let keyboard::Event::ModifiersChanged(modifiers) = event {
        return Some(Message::ModifiersChanged(*modifiers));
    }

    let keyboard::Event::KeyPressed {
        key,
        physical_key,
        modifiers,
        repeat: false,
        ..
    } = event
    else {
        return None;
    };

    if *key == Key::Named(key::Named::Escape) {
        return Some(Message::Escape);
    }

    is_chat_search(key, *physical_key, *modifiers).then_some(Message::Search(SearchMessage::ShowInChat))
}

/// Ctrl+Alt+Shift+F, the same as in WhatsApp Web.
pub fn is_chat_search(key: &Key, physical_key: key::Physical, modifiers: Modifiers) -> bool {
    let wanted = Modifiers::CTRL | Modifiers::ALT | Modifiers::SHIFT;

    modifiers.contains(wanted) && key.to_latin(physical_key) == Some('f')
}
