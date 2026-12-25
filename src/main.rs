mod app;
mod notification;
mod paths;
mod picture;
mod store;
mod view;
mod whatsapp;

use std::sync::Arc;

use app::App;
use store::Store;

fn main() -> iced::Result {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();

    if let Err(error) = paths::create_data_dirs() {
        eprintln!("failed to create the data folder: {error}");
        std::process::exit(1);
    }

    // two instances on one session would corrupt the encryption state
    let Some(_lock) = paths::lock_instance() else {
        eprintln!("wa-iced is already running");
        std::process::exit(1);
    };

    let store = match Store::open(&paths::chats_file()) {
        Ok(store) => Arc::new(store),
        Err(error) => {
            eprintln!("failed to open the chat database: {error}");
            std::process::exit(1);
        }
    };

    iced::application(move || App::new(store.clone()), App::update, view::view)
        .title("wa-iced")
        .theme(view::style::theme)
        .subscription(App::subscription)
        .window_size((1080.0, 720.0))
        .exit_on_close_request(false)
        .run()
}
