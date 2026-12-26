#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
use self::linux::Device;
#[cfg(windows)]
use self::windows::Device;
use super::sound::Sample;

// the sound is heard this long after it was asked for
pub const LATENCY: Duration = Duration::from_millis(80);

// writes the next samples, with silence when there are none
pub trait Fill: FnMut(&mut [Sample]) + Send + 'static {}

impl<T: FnMut(&mut [Sample]) + Send + 'static> Fill for T {}

// asks for samples as fast as they are played
pub enum Speaker {
    Device(Device),
    // for a video without sound, and for tests
    Silent(Clock),
}

impl Speaker {
    // starts paused
    pub fn open(rate: u32, fill: impl Fill) -> Result<Self, String> {
        if cfg!(test) {
            return Self::silent(rate, fill);
        }

        Device::open(rate, fill).map(Self::Device)
    }

    pub fn silent(rate: u32, fill: impl Fill) -> Result<Self, String> {
        Clock::start(rate, fill).map(Self::Silent)
    }

    pub fn set_paused(&self, is_paused: bool) -> Result<(), String> {
        match self {
            Speaker::Device(device) => device.set_paused(is_paused),
            Speaker::Silent(clock) => {
                clock.state.is_paused.store(is_paused, Ordering::Relaxed);
                clock.thread.unpark();

                Ok(())
            }
        }
    }
}

// takes the samples in time without playing them
pub struct Clock {
    state: Arc<ClockState>,
    thread: thread::Thread,
}

struct ClockState {
    is_paused: AtomicBool,
    is_stopped: AtomicBool,
}

impl Clock {
    fn start(rate: u32, mut fill: impl Fill) -> Result<Self, String> {
        const STEP: Duration = Duration::from_millis(20);

        let state = Arc::new(ClockState {
            is_paused: AtomicBool::new(true),
            is_stopped: AtomicBool::new(false),
        });
        let shared = state.clone();

        let run = move || {
            let mut last = Instant::now();

            while !shared.is_stopped.load(Ordering::Relaxed) {
                if shared.is_paused.load(Ordering::Relaxed) {
                    thread::park();
                    last = Instant::now();
                    continue;
                }

                thread::sleep(STEP);

                let now = Instant::now();
                let count = (now - last).as_secs_f32() * rate as f32;
                last = now;

                fill(&mut vec![[0.0; 2]; count as usize]);
            }
        };

        let thread = thread::Builder::new()
            .name("clock".into())
            .spawn(run)
            .map_err(|error| error.to_string())?;

        Ok(Self {
            state,
            thread: thread.thread().clone(),
        })
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        self.state.is_stopped.store(true, Ordering::Relaxed);
        self.thread.unpark();
    }
}
