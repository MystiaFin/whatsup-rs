#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use self::linux::Microphone;
#[cfg(windows)]
pub use self::windows::Microphone;

// gets one channel, as it is recorded
pub trait Take: FnMut(&[f32]) + Send + 'static {}

impl<T: FnMut(&[f32]) + Send + 'static> Take for T {}
