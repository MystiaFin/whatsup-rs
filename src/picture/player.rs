use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use tokio::sync::mpsc::error::TryRecvError;
use tokio::sync::mpsc::{Receiver, Sender, channel};

use super::packed::Packed;
use super::{Frame, Frames, open};

/// One waits here, the decoder has another one in its hands. It pauses until there is room.
const FRAMES_AHEAD: usize = 1;
/// the decoder can be slower than the animation, this is how long to wait for it
const LATE_PAUSE: Duration = Duration::from_millis(30);
// a frame may come this much early, so animations next to each other share a repaint
const EARLY: Duration = Duration::from_millis(15);

/// Shows an animation while it is being decoded, so its length takes no memory.
/// Dropping it ends the decoder, even in the middle of a frame.
#[derive(Debug)]
pub struct Player {
    pub frame: Frame,
    shown_at: Option<Instant>,
    is_over: bool,
    frames: Decoding,
}

#[derive(Debug)]
struct Decoding {
    frames: Receiver<Result<Frame, String>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Decoding {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Player {
    /// Ready once there is something to show.
    pub async fn open(file: Vec<u8>) -> Result<Self, String> {
        let file: Arc<[u8]> = file.into();

        Self::start(move |stop| open(file.clone(), stop.clone())).await
    }

    pub async fn start(
        open: impl Fn(&Arc<AtomicBool>) -> Result<Frames, String> + Send + 'static,
    ) -> Result<Self, String> {
        let (sender, frames) = channel(FRAMES_AHEAD);
        let stop = Arc::new(AtomicBool::new(false));
        let mut frames = Decoding {
            frames,
            stop: stop.clone(),
        };

        thread::Builder::new()
            .name("sticker".into())
            .spawn(move || decode(open, &stop, &sender))
            .map_err(|error| error.to_string())?;

        let first = frames.frames.recv().await;

        Ok(Self {
            frame: first.ok_or("the picture could not be read")??,
            shown_at: None,
            is_over: false,
            frames,
        })
    }

    /// Moves on when it is time to. Returns when to look again, None for a still picture.
    pub fn advance(&mut self, now: Instant) -> Option<Instant> {
        if self.is_over {
            return None;
        }

        let shown_at = *self.shown_at.get_or_insert(now);
        let end = shown_at + self.frame.delay;

        if now + EARLY < end {
            return Some(end);
        }

        match self.frames.frames.try_recv() {
            Ok(Ok(frame)) => {
                // the screen refreshes a bit after the end of a frame, the next one makes
                // up for it. after a real pause there is nothing to catch up
                let is_on_time = now.saturating_duration_since(end) < frame.delay;
                let shown_at = if is_on_time { end } else { now };

                self.frame = frame;
                self.shown_at = Some(shown_at);

                Some(shown_at + self.frame.delay)
            }
            // the frame stays for longer, none are skipped to catch up
            Err(TryRecvError::Empty) => Some(now + LATE_PAUSE),
            Ok(Err(_)) | Err(TryRecvError::Disconnected) => {
                self.is_over = true;

                None
            }
        }
    }
}

/// Runs on its own thread, over and over until the player is gone.
fn decode(
    open: impl Fn(&Arc<AtomicBool>) -> Result<Frames, String>,
    stop: &Arc<AtomicBool>,
    player: &Sender<Result<Frame, String>>,
) {
    loop {
        let mut count = 0;
        let mut packed = Some(Packed::default());

        let frames = match open(stop) {
            Ok(frames) => frames,
            Err(error) => {
                let _ = player.blocking_send(Err(error));
                return;
            }
        };

        for frame in frames {
            // a cut off file still plays what came before
            if frame.is_err() && count > 0 {
                break;
            }

            if let Ok(frame) = &frame {
                packed = packed.and_then(|packed| packed.with(frame));
            }

            let is_broken = frame.is_err();

            if player.blocking_send(frame).is_err() || is_broken {
                return;
            }

            count += 1;
        }

        // nothing moves in a single frame
        if count < 2 {
            return;
        }

        if let Some(packed) = packed {
            return repeat(&packed, player);
        }
    }
}

fn repeat(packed: &Packed, player: &Sender<Result<Frame, String>>) {
    loop {
        for frame in packed.frames() {
            let is_broken = frame.is_err();

            if player.blocking_send(frame).is_err() || is_broken {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::gif::tests::huge_frame;
    use super::super::tests::{gif, shade_of};
    use super::*;
    use iced::futures::executor::block_on;
    use iced::widget::image::Handle;
    use std::sync::Weak;
    use std::sync::atomic::AtomicUsize;

    /// The thread holds the flag for as long as it runs.
    fn wait_for_end(thread: &Weak<AtomicBool>) -> bool {
        for _ in 0..200 {
            if thread.upgrade().is_none() {
                return true;
            }

            thread::sleep(Duration::from_millis(10));
        }

        false
    }

    /// Lets time pass without waiting for it, except for a slow decoder.
    fn play(player: &mut Player, now: &mut Instant, count: usize) -> Vec<u8> {
        let mut shades = vec![shade_of(&player.frame)];

        while shades.len() < count {
            let shown_at = player.shown_at;
            *now = player.advance(*now).expect("the animation ended");

            if player.shown_at != shown_at && shown_at.is_some() {
                shades.push(shade_of(&player.frame));
            } else {
                thread::sleep(Duration::from_micros(200));
            }
        }

        shades
    }

    #[test]
    fn long_animation_keeps_every_frame_and_starts_again() {
        let mut player = block_on(Player::open(gif(200))).unwrap();
        let shades = play(&mut player, &mut Instant::now(), 450);
        let expected: Vec<u8> = (0..450_u32).map(|index| (index % 200) as u8).collect();

        assert_eq!(shades, expected);
    }

    #[test]
    fn slow_screen_does_not_slow_the_animation() {
        let mut player = block_on(Player::open(gif(200))).unwrap();
        let start = Instant::now();
        let delay = player.frame.delay;
        let refresh = Duration::from_micros(16_667);
        let mut refreshes = 0;

        while refresh * refreshes < delay * 50 {
            player.advance(start + refresh * refreshes);
            thread::sleep(Duration::from_millis(1));
            refreshes += 1;
        }

        let shown = shade_of(&player.frame);
        assert!((49..=50).contains(&shown), "{shown} frames instead of 50");
    }

    #[test]
    fn decoder_waits_when_nobody_takes_its_frames() {
        let decoded = Arc::new(AtomicUsize::new(0));
        let counter = decoded.clone();

        let endless = move |_: &Arc<AtomicBool>| {
            let counter = counter.clone();
            let frames = std::iter::repeat_with(move || {
                counter.fetch_add(1, Ordering::Relaxed);

                Ok(Frame {
                    handle: Handle::from_rgba(1, 1, vec![0; 4]),
                    delay: Duration::from_millis(20),
                })
            });

            Ok(Box::new(frames) as Frames)
        };

        let mut player = block_on(Player::start(endless)).unwrap();
        play(&mut player, &mut Instant::now(), 50);
        thread::sleep(Duration::from_millis(100));

        // the one on screen, one that waits and one that found no room
        assert_eq!(decoded.load(Ordering::Relaxed), 50 + FRAMES_AHEAD + 1);
    }

    #[test]
    fn still_picture_ends_its_thread() {
        let mut player = block_on(Player::open(gif(1))).unwrap();
        let mut now = Instant::now();

        while let Some(next) = player.advance(now) {
            now = next;
            thread::sleep(Duration::from_millis(1));
        }

        // the player still has its own
        assert_eq!(Arc::strong_count(&player.frames.stop), 1);
        assert_eq!(shade_of(&player.frame), 0);
    }

    #[test]
    fn dropped_player_stops_its_thread() {
        let player = block_on(Player::open(gif(200))).unwrap();
        let thread = Arc::downgrade(&player.frames.stop);

        assert!(thread.upgrade().is_some());
        drop(player);
        assert!(wait_for_end(&thread));
    }

    #[test]
    fn closing_stops_in_the_middle_of_a_frame() {
        let file: Arc<[u8]> = huge_frame(65_000).into();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();

        let started = Instant::now();
        let decoder = thread::spawn(move || open(file, stopped).unwrap().next());

        thread::sleep(Duration::from_millis(20));
        assert!(!decoder.is_finished());

        stop.store(true, Ordering::Relaxed);
        assert!(decoder.join().unwrap().unwrap().is_err());
        assert!(started.elapsed() < Duration::from_secs(1));
    }
}
