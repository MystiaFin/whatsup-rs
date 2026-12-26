#[cfg(target_os = "linux")]
mod links;
#[cfg(target_os = "linux")]
#[path = "desktop/wayland.rs"]
mod system;
#[cfg(windows)]
#[path = "desktop/windows.rs"]
mod system;

pub use system::{Desktop, watch};

use std::path::PathBuf;

// what another program hands over, by pasting or by dropping it on the window
#[derive(Debug, Clone)]
pub enum Arrival {
    // whether files are held over the window
    Hovered(bool),
    Files(Vec<PathBuf>),
    Picture(Vec<u8>),
}
