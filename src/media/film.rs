use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use iced::widget::image::Handle;
use tokio::sync::mpsc as frames;

use super::movie::{Movie, Picture, Step};
use super::playback::{Playback, Position, Settings};

// one waits here, one in the hands of the decoder and one is on screen
const PICTURES_AHEAD: usize = 1;
// a picture that is later than this is not worth drawing
const LATEST: f64 = 0.05;
// but a slow computer still shows some
const LONGEST_STILL: Duration = Duration::from_millis(300);
const PAUSE: Duration = Duration::from_millis(15);

// a video with its sound. the sound is the clock, the pictures follow it.
// dropping it ends both
pub struct Film {
    pub playback: Playback,
    // the shape of the video
    pub size: (u32, u32),
    pub shown: Handle,
    shown_jump: u64,
    position: Position,
    // decoded, but it is not its time yet
    next: Option<Shown>,
    coming: frames::Receiver<Shown>,
    room: OpenRoom,
}

struct Shown {
    at: f64,
    // of the playback, after a jump the older ones are dropped
    jump: u64,
    handle: Handle,
}

// how many pixels the screen has for it
struct Room {
    width: AtomicU32,
    height: AtomicU32,
    is_closed: AtomicBool,
}

// the decoder ends when this is gone, also while the film still opens
struct OpenRoom(Arc<Room>);

struct Start {
    seconds: f64,
    size: (u32, u32),
    first: Handle,
}

impl Film {
    // ready once there is something to show
    pub async fn open(path: PathBuf, room: (u32, u32), volume: f32) -> Result<Self, String> {
        let room = OpenRoom(Arc::new(Room {
            width: AtomicU32::new(room.0),
            height: AtomicU32::new(room.1),
            is_closed: AtomicBool::new(false),
        }));
        let (started, start) = tokio::sync::oneshot::channel();
        let (positions, position) = mpsc::channel();
        let (sender, coming) = frames::channel(PICTURES_AHEAD);

        let (file, shared) = (path.clone(), room.0.clone());
        let run = move || {
            let mut movie = match open_movie(file, &shared) {
                Ok((movie, start)) => {
                    let _ = started.send(Ok(start));

                    movie
                }
                Err(error) => {
                    let _ = started.send(Err(error));

                    return;
                }
            };

            // it is gone when nobody waits any more
            let Ok(position) = position.recv() else {
                return;
            };

            if let Err(error) = follow(&mut movie, &position, &shared, &sender) {
                log::warn!("a video stopped: {error}");
            }
        };

        thread::Builder::new()
            .name("video".into())
            .spawn(run)
            .map_err(|error| error.to_string())?;

        let start = start
            .await
            .map_err(|_| String::from("the decoder failed"))??;

        let settings = Settings {
            volume,
            ..Settings::default()
        };
        let playback = Playback::start_video(path, settings, start.seconds);
        let position = playback.position();

        positions
            .send(position.clone())
            .map_err(|error| error.to_string())?;

        Ok(Self {
            playback,
            size: start.size,
            shown: start.first,
            shown_jump: 0,
            position,
            next: None,
            coming,
            room,
        })
    }

    // in pixels of the screen, the next pictures have this size
    pub fn set_room(&self, width: u32, height: u32) {
        self.room.0.width.store(width, Ordering::Relaxed);
        self.room.0.height.store(height, Ordering::Relaxed);
    }

    // moves on to the picture for this moment. returns when to look again, none while
    // nothing moves
    pub fn advance(&mut self) -> Option<Duration> {
        let now = self.position.seconds();
        let (jump, _) = self.position.jump();

        while let Some(next) = self.next.take().or_else(|| self.coming.try_recv().ok()) {
            if next.jump != jump {
                continue;
            }

            // after a jump, the first one is right in any case
            if next.at > now && self.shown_jump == jump {
                let wait = Duration::from_secs_f64((next.at - now).min(1.0));
                self.next = Some(next);

                return self.position.is_playing().then_some(wait.max(PAUSE));
            }

            self.shown = next.handle;
            self.shown_jump = jump;
        }

        let is_moving = self.position.is_playing() || self.shown_jump != jump;

        is_moving.then_some(PAUSE)
    }
}

impl Drop for OpenRoom {
    fn drop(&mut self) {
        self.0.is_closed.store(true, Ordering::Relaxed);
    }
}

impl Room {
    fn size(&self) -> (u32, u32) {
        (
            self.width.load(Ordering::Relaxed),
            self.height.load(Ordering::Relaxed),
        )
    }
}

fn open_movie(path: PathBuf, room: &Room) -> Result<(Movie, Start), String> {
    let mut movie = Movie::open(&path)?;

    while !room.is_closed.load(Ordering::Relaxed) {
        match movie.step(|_| Some(room.size()))? {
            Step::Shown(picture) => {
                let start = Start {
                    seconds: movie.seconds(),
                    size: picture.pixels.dimensions(),
                    first: to_handle(picture),
                };

                return Ok((movie, start));
            }
            Step::Skipped => {}
            Step::End => return Err(String::from("the video has no pictures")),
        }
    }

    Err(String::from("nobody looks any more"))
}

fn follow(
    movie: &mut Movie,
    position: &Position,
    room: &Room,
    screen: &frames::Sender<Shown>,
) -> Result<(), String> {
    let mut jump = 0;
    let mut shown_at = Instant::now();
    let mut is_over = false;

    while !room.is_closed.load(Ordering::Relaxed) {
        let (wanted_jump, target) = position.jump();
        let has_jumped = wanted_jump != jump;

        if has_jumped {
            movie.seek(target)?;
            jump = wanted_jump;
            is_over = false;
            shown_at = Instant::now() - LONGEST_STILL;
        }

        if is_over {
            thread::sleep(PAUSE);
            continue;
        }

        let now = position.seconds();
        let is_still = shown_at.elapsed() >= LONGEST_STILL;
        let step = movie.step(|at| (at >= now - LATEST || is_still).then(|| room.size()))?;

        match step {
            Step::Shown(picture) => {
                let shown = Shown {
                    at: picture.at,
                    jump,
                    handle: to_handle(picture),
                };

                // waits for the screen, which stops when it is not visible
                if screen.blocking_send(shown).is_err() {
                    return Ok(());
                }

                shown_at = Instant::now();
            }
            Step::Skipped => movie.catch_up(now)?,
            Step::End => is_over = true,
        }
    }

    Ok(())
}

fn to_handle(picture: Picture) -> Handle {
    let (width, height) = picture.pixels.dimensions();

    Handle::from_rgba(width, height, picture.pixels.into_raw())
}

#[cfg(test)]
mod tests {
    use super::super::movie::tests::sample;
    use super::super::playback::{State, wait_until};
    use super::*;
    use iced::futures::executor::block_on;
    use std::cell::RefCell;

    fn grey_of(film: &Film) -> u8 {
        let Handle::Rgba { width, height, pixels, .. } = &film.shown else {
            panic!("expected pixels");
        };

        pixels[(width * (height / 2) + width / 2) as usize * 4]
    }

    #[test]
    fn pictures_follow_the_sound() {
        let film = block_on(Film::open(sample("clip.mp4"), (64, 64), 1.0)).unwrap();
        let film = RefCell::new(film);
        assert_eq!(film.borrow().size, (64, 48));

        let reaches = |seconds: f64| {
            let mut film = film.borrow_mut();
            film.advance();

            film.position.seconds() > seconds
        };

        // each tenth of a second is ten steps brighter
        wait_until(|| reaches(0.55));
        let grey = grey_of(&film.borrow());
        assert!((56..=76).contains(&grey), "{grey}");

        film.borrow().playback.seek(1.65);
        wait_until(|| {
            film.borrow_mut().advance();

            grey_of(&film.borrow()) >= 180
        });

        wait_until(|| {
            film.borrow_mut().advance();

            film.borrow().playback.state() == State::Finished
        });
        assert_eq!(film.borrow_mut().advance(), None);
    }

    #[test]
    fn a_film_that_was_closed_does_not_open() {
        let room = Room {
            width: AtomicU32::new(64),
            height: AtomicU32::new(64),
            is_closed: AtomicBool::new(true),
        };

        assert!(open_movie(sample("clip.mp4"), &room).is_err());
    }

    #[test]
    fn a_paused_film_shows_where_it_jumps_to() {
        let film = block_on(Film::open(sample("clip.mp4"), (64, 64), 1.0)).unwrap();
        film.playback.pause();
        film.playback.seek(1.5);

        let film = RefCell::new(film);
        wait_until(|| film.borrow_mut().advance().is_none());

        let grey = grey_of(&film.borrow());
        assert!((160..=172).contains(&grey), "{grey}");
    }
}
