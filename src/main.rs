// no black window behind the app
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod desktop;
mod media;
mod memory;
mod notification;
mod password;
mod paths;
mod phone;
mod picture;
mod store;
mod view;
mod whatsapp;

use std::sync::Arc;

use app::App;
use iced::{Size, window};
use store::Store;

fn main() -> iced::Result {
    memory::return_what_is_freed();

    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();

    if let Err(error) = paths::create_data_dirs() {
        eprintln!("failed to create the data folder: {error}");
        std::process::exit(1);
    }

    // two instances on one session would corrupt the encryption state
    let Some(_lock) = paths::lock_instance() else {
        eprintln!("whatsup-rs is already running");
        std::process::exit(1);
    };

    if let Err(error) = paths::remove_unfinished() {
        log::warn!("failed to remove unfinished files: {error}");
    }

    let store = match Store::open(&paths::chats_file()) {
        Ok(store) => Arc::new(store),
        Err(error) => {
            eprintln!("failed to open the chat database: {error}");
            std::process::exit(1);
        }
    };

    iced::application(move || App::new(store.clone()), App::update, view::view)
        .title(App::title)
        .theme(App::theme)
        .default_font(view::style::FONT)
        .font(include_bytes!("../assets/fonts/Roboto-Regular.ttf"))
        .font(include_bytes!("../assets/fonts/Roboto-Medium.ttf"))
        .font(include_bytes!("../assets/fonts/Roboto-Bold.ttf"))
        .font(include_bytes!("../assets/fonts/Roboto-Italic.ttf"))
        .subscription(App::subscription)
        .window(window_settings())
        .exit_on_close_request(false)
        .run()
}

fn window_settings() -> window::Settings {
    window::Settings {
        size: app::WINDOW_SIZE,
        min_size: Some(Size::new(860.0, 560.0)),
        // the desktop finds the name and the icon of the window with it
        #[cfg(target_os = "linux")]
        platform_specific: window::settings::PlatformSpecific {
            application_id: String::from("whatsup-rs"),
            ..Default::default()
        },
        ..window::Settings::default()
    }
}
