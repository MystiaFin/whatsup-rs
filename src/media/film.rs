use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use iced::widget::image::Handle;
use tokio::sync::oneshot;

use super::mpv::{Player, Screen};

// a picture is on screen this long after mpv has it, at most
const LOOK_AGAIN: Duration = Duration::from_millis(5);
// while nothing plays
const LOOK_SLOWLY: Duration = Duration::from_millis(30);
// after a jump or in a new size, a picture comes within this time even when it is paused
const SETTLING: Duration = Duration::from_secs(1);
const LONGEST_START: Duration = Duration::from_secs(8);

// a video with its sound, mpv plays both. dropping it ends them
pub struct Film {
    player: Arc<Player>,
    shared: Arc<Shared>,
    pub shown: Handle,
    pub seconds: f64,
    pub speed: f32,
    // the shape of the video
    pub size: (f32, f32),
    settles_until: Instant,
}

// between the window and the thread that waits for the pictures
struct Shared {
    // how many pixels the screen has for it
    room: Mutex<(u32, u32)>,
    // not on screen yet
    next: Mutex<Option<Handle>>,
    is_playing: AtomicBool,
    is_closed: AtomicBool,
}

struct Start {
    player: Arc<Player>,
    first: Handle,
}

impl Film {
    // ready once there is something to show
    pub async fn open(path: PathBuf, room: (u32, u32), is_silent: bool) -> Result<Self, String> {
        let shared = Arc::new(Shared {
            room: Mutex::new(room),
            next: Mutex::new(None),
            is_playing: AtomicBool::new(true),
            is_closed: AtomicBool::new(false),
        });
        let (started, start) = oneshot::channel();
        let for_thread = shared.clone();

        thread::Builder::new()
            .name("video".into())
            .spawn(move || run(&path, is_silent, &for_thread, started))
            .map_err(|error| error.to_string())?;

        let start = start.await.map_err(|error| error.to_string())??;

        let (width, height) = size_of(&start.player);

        Ok(Self {
            speed: 1.0,
            size: (width as f32, height as f32),
            seconds: start.player.number("duration").unwrap_or(0.0),
            player: start.player,
            shared,
            shown: start.first,
            settles_until: Instant::now(),
        })
    }

    // false when it is paused or over
    pub fn is_playing(&self) -> bool {
        self.shared.is_playing.load(Ordering::Relaxed)
    }

    pub fn position(&self) -> f64 {
        self.player.number("time-pos").unwrap_or(0.0)
    }

    pub fn toggle(&mut self) {
        let is_playing = !self.is_playing();

        if is_playing && self.player.get("eof-reached").as_deref() == Some("yes") {
            self.seek(0.0);
        }

        self.player.set("pause", if is_playing { "no" } else { "yes" });
        self.shared.is_playing.store(is_playing, Ordering::Relaxed);
    }

    pub fn seek(&mut self, seconds: f64) {
        self.player.command(&["seek", &seconds.to_string(), "absolute+exact"]);
        self.settles_until = Instant::now() + SETTLING;
    }

    pub fn set_silent(&self, is_silent: bool) {
        set_silent(&self.player, is_silent);
    }

    pub fn set_speed(&mut self, speed: f32) {
        self.player.set("speed", &speed.to_string());
        self.speed = speed;
    }

    // in pixels of the screen, the next pictures have this size
    pub fn set_room(&mut self, width: u32, height: u32) {
        let mut room = lock(&self.shared.room);

        if *room != (width, height) {
            *room = (width, height);
            self.settles_until = Instant::now() + SETTLING;
        }
    }

    // takes the newest picture. returns when to look again, none while nothing moves
    pub fn advance(&mut self) -> Option<Duration> {
        if let Some(next) = lock(&self.shared.next).take() {
            self.shown = next;
        }

        let is_moving = self.is_playing() || Instant::now() < self.settles_until;

        is_moving.then_some(LOOK_AGAIN)
    }
}

impl Drop for Film {
    fn drop(&mut self) {
        self.shared.is_closed.store(true, Ordering::Relaxed);
    }
}

fn run(
    path: &Path,
    is_silent: bool,
    shared: &Shared,
    started: oneshot::Sender<Result<Start, String>>,
) {
    match start(path, is_silent, shared, &started) {
        Ok((start, screen)) => {
            let player = start.player.clone();

            // it fails when nobody waits any more
            if started.send(Ok(start)).is_ok() {
                follow(&player, screen, shared);
            }
        }
        Err(error) => {
            let _ = started.send(Err(error));
        }
    }
}

fn start(
    path: &Path,
    is_silent: bool,
    shared: &Shared,
    started: &oneshot::Sender<Result<Start, String>>,
) -> Result<(Start, Screen), String> {
    let player = Arc::new(Player::open(path)?);
    let mut screen = Screen::new(player.clone())?;
    let latest = Instant::now() + LONGEST_START;

    set_silent(&player, is_silent);

    while !screen.has_new_picture() {
        if player.has_ended() || started.is_closed() || Instant::now() > latest {
            return Err(String::from("the video has no pictures"));
        }

        thread::sleep(LOOK_AGAIN);
    }

    let size = size_in(&player, *lock(&shared.room));
    let first = paint(&mut screen, size);

    Ok((Start { player, first }, screen))
}

fn follow(player: &Player, mut screen: Screen, shared: &Shared) {
    let mut painted = (0, 0);

    while !shared.is_closed.load(Ordering::Relaxed) {
        let size = size_in(player, *lock(&shared.room));

        if screen.has_new_picture() || size != painted {
            let picture = paint(&mut screen, size);

            *lock(&shared.next) = Some(picture);
            painted = size;

            continue;
        }

        // mpv pauses at the end by itself
        let is_playing = player.get("pause").as_deref() == Some("no");
        shared.is_playing.store(is_playing, Ordering::Relaxed);

        thread::sleep(if is_playing { LOOK_AGAIN / 2 } else { LOOK_SLOWLY });
    }
}

fn paint(screen: &mut Screen, (width, height): (u32, u32)) -> Handle {
    Handle::from_rgba(width, height, screen.paint(width, height))
}

// as it is shown, so after it was turned
fn size_of(player: &Player) -> (f64, f64) {
    let side = |name| player.number(name).filter(|side| *side >= 1.0).unwrap_or(1.0);

    (side("dwidth"), side("dheight"))
}

// as large as it fits, with the shape of the video
fn size_in(player: &Player, room: (u32, u32)) -> (u32, u32) {
    let (width, height) = size_of(player);
    let scale = f64::min(f64::from(room.0) / width, f64::from(room.1) / height);
    let fit = |side: f64| ((side * scale).round() as u32).max(1);

    (fit(width), fit(height))
}

fn set_silent(player: &Player, is_silent: bool) {
    player.set("mute", if is_silent { "yes" } else { "no" });
}

fn lock<T>(value: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::super::movie::tests::sample;
    use super::super::playback::wait_until;
    use super::*;
    use iced::futures::executor::block_on;
    use std::cell::RefCell;

    fn open(name: &str) -> Result<RefCell<Film>, String> {
        block_on(Film::open(sample(name), (64, 64), false)).map(RefCell::new)
    }

    // moves on, then looks at the brightness in the middle
    fn grey_of(film: &RefCell<Film>) -> u8 {
        let mut film = film.borrow_mut();
        film.advance();

        let Handle::Rgba { width, height, pixels, .. } = &film.shown else {
            panic!("expected pixels");
        };

        pixels[(width * (height / 2) + width / 2) as usize * 4]
    }

    #[test]
    fn a_film_plays_to_its_end_and_again() {
        let film = open("clip.mp4").unwrap();

        // each tenth of a second is ten steps brighter
        wait_until(|| film.borrow().position() > 0.55);
        let grey = grey_of(&film);
        assert!((46..=86).contains(&grey), "{grey}");

        film.borrow_mut().seek(1.65);
        wait_until(|| grey_of(&film) >= 180);
        wait_until(|| !film.borrow().is_playing());

        film.borrow_mut().toggle();
        wait_until(|| grey_of(&film) < 100);
        assert!(film.borrow().is_playing());
    }

    #[test]
    fn a_paused_film_shows_where_it_jumps_to() {
        let film = open("clip.mp4").unwrap();
        film.borrow_mut().toggle();
        film.borrow_mut().seek(1.5);

        wait_until(|| (155..=177).contains(&grey_of(&film)));
        assert!(!film.borrow().is_playing());
    }

    #[test]
    fn a_file_that_is_no_video_does_not_open() {
        let path = std::env::temp_dir().join("whatsup-rs-no-video.mp4");
        std::fs::write(&path, "#EXTM3U\n/etc/hostname\n").expect("failed to write");

        assert!(block_on(Film::open(path, (64, 64), false)).is_err());
    }
}
