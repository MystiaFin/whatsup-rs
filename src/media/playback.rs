use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Instant;

use super::sound::{Piece, Sample, Sound};
use super::speaker::{LATENCY, Speaker};
use super::stretch::Stretch;

// this much is decoded before it is played
const SECONDS_AHEAD: f64 = 0.3;

// how a file is played, it can change at any time
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub speed: f32,
    // 0 to 1
    pub volume: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            speed: 1.0,
            volume: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum State {
    Playing,
    Paused,
    // stays at the end until it is told to go somewhere else
    Finished,
    Failed(String),
}

/*
 * the sound of one file. one thread decodes, the speaker takes what it needs, and this
 * tells both what to do. dropping it ends them
 */
pub struct Playback {
    shared: Arc<Shared>,
}

// tells how far a playback is, for a video that follows it
#[derive(Clone)]
pub struct Position(Arc<Shared>);

struct Shared {
    now: Mutex<Now>,
    // the thread has something to do
    changed: Condvar,
}

struct Now {
    state: State,
    settings: Settings,
    wanted_place: Option<f64>,
    // counts the jumps
    jump: u64,
    is_stopped: bool,

    waiting: VecDeque<Waiting>,
    // nothing more comes after what waits
    is_decoded: bool,
    // of the sound that was asked for last, and when that was
    position: f64,
    asked_at: Instant,
    // how much was asked for then
    asked_seconds: f64,
    seconds: Option<f64>,
}

// decoded and not played yet
struct Waiting {
    at: f64,
    // seconds of the file for each sample
    step: f64,
    samples: Vec<Sample>,
    played: usize,
}

enum Order {
    Decode,
    Jump(f64),
    SetPaused(bool),
    Stop,
}

impl Playback {
    pub fn start(path: PathBuf, settings: Settings) -> Self {
        Self::open(path, settings, None)
    }

    // it can be without sound, then only the time runs
    pub fn start_video(path: PathBuf, settings: Settings, seconds: f64) -> Self {
        Self::open(path, settings, Some(seconds))
    }

    fn open(path: PathBuf, settings: Settings, silent_seconds: Option<f64>) -> Self {
        let shared = Arc::new(Shared {
            now: Mutex::new(Now {
                state: State::Playing,
                settings,
                wanted_place: None,
                jump: 0,
                is_stopped: false,
                waiting: VecDeque::new(),
                is_decoded: false,
                position: 0.0,
                asked_at: Instant::now(),
                asked_seconds: 0.0,
                seconds: silent_seconds,
            }),
            changed: Condvar::new(),
        });
        let inside = shared.clone();

        let run = move || {
            // a damaged file can make a decoder panic
            let played = AssertUnwindSafe(|| play(&path, silent_seconds, &inside));
            let result = catch_unwind(played).unwrap_or_else(|_| Err("the decoder failed".into()));

            if let Err(error) = result {
                inside.lock().state = State::Failed(error);
            }
        };

        if let Err(error) = thread::Builder::new().name("sound".into()).spawn(run) {
            shared.lock().state = State::Failed(error.to_string());
        }

        Self { shared }
    }

    pub fn state(&self) -> State {
        self.shared.lock().state.clone()
    }

    pub fn position(&self) -> Position {
        Position(self.shared.clone())
    }

    // in seconds, none until the file is open or when it does not say it
    pub fn seconds(&self) -> Option<f64> {
        self.shared.lock().seconds
    }

    // at the end it starts again
    pub fn play(&self) {
        let mut now = self.shared.lock();

        if now.state == State::Finished {
            now.jump_to(0.0);
        }

        if matches!(now.state, State::Paused | State::Finished) {
            now.state = State::Playing;
            self.shared.changed.notify_all();
        }
    }

    pub fn pause(&self) {
        let mut now = self.shared.lock();

        if now.state == State::Playing {
            now.position = now.heard_at();
            now.asked_seconds = 0.0;
            now.state = State::Paused;
            self.shared.changed.notify_all();
        }
    }

    pub fn seek(&self, seconds: f64) {
        let mut now = self.shared.lock();
        let end = now.seconds.unwrap_or(f64::MAX);

        now.jump_to(seconds.clamp(0.0, end));

        if now.state == State::Finished {
            now.state = State::Paused;
        }

        self.shared.changed.notify_all();
    }

    pub fn set(&self, settings: Settings) {
        self.shared.lock().settings = settings;
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.shared.lock().is_stopped = true;
        self.shared.changed.notify_all();
    }
}

impl Position {
    // in seconds
    pub fn seconds(&self) -> f64 {
        self.0.lock().heard_at()
    }

    // a new number after each jump
    pub fn jump(&self) -> (u64, f64) {
        let now = self.0.lock();

        (now.jump, now.position)
    }

    pub fn is_playing(&self) -> bool {
        self.0.lock().state == State::Playing
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait_for_order(&self, is_paused: bool) -> Order {
        let mut now = self.lock();

        loop {
            if now.is_stopped {
                return Order::Stop;
            }

            if let Some(place) = now.wanted_place.take() {
                return Order::Jump(place);
            }

            let should_pause = now.state != State::Playing;

            if should_pause != is_paused {
                return Order::SetPaused(should_pause);
            }

            if !now.is_decoded && now.seconds_ahead() < SECONDS_AHEAD {
                return Order::Decode;
            }

            now = self
                .changed
                .wait(now)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    // called by the speaker
    fn fill(&self, samples: &mut [Sample], rate: u32) {
        let mut now = self.lock();

        samples.fill([0.0; 2]);

        if now.state != State::Playing {
            return;
        }

        let volume = now.settings.volume;
        let mut filled = 0;

        while let Some(piece) = now.waiting.front_mut() {
            let rest = &piece.samples[piece.played..];
            let count = usize::min(rest.len(), samples.len() - filled);

            for (sample, [left, right]) in samples[filled..].iter_mut().zip(rest) {
                *sample = [left * volume, right * volume];
            }

            filled += count;
            piece.played += count;

            let position = piece.at + piece.played as f64 * piece.step;
            let is_played = piece.played == piece.samples.len();

            now.position = position;

            if is_played {
                now.waiting.pop_front();
            }

            if filled == samples.len() {
                break;
            }
        }

        now.asked_at = Instant::now();
        now.asked_seconds = filled as f64 / f64::from(rate);

        if now.waiting.is_empty() && now.is_decoded {
            now.position = now.seconds.unwrap_or(now.position);
            now.asked_seconds = 0.0;
            now.state = State::Finished;
        }

        self.changed.notify_all();
    }
}

impl Now {
    fn jump_to(&mut self, seconds: f64) {
        self.wanted_place = Some(seconds);
        self.position = seconds;
        self.asked_seconds = 0.0;
        self.jump += 1;
        self.waiting.clear();
        self.is_decoded = false;
    }

    // between two questions of the speaker the time goes on
    fn heard_at(&self) -> f64 {
        if self.state != State::Playing || self.asked_seconds == 0.0 {
            return self.position;
        }

        let since = f64::min(self.asked_at.elapsed().as_secs_f64(), self.asked_seconds);
        let ahead = self.asked_seconds + LATENCY.as_secs_f64() - since;

        f64::max(self.position - ahead * f64::from(self.settings.speed), 0.0)
    }

    fn seconds_ahead(&self) -> f64 {
        let mut ahead = 0.0;

        for piece in &self.waiting {
            ahead += (piece.samples.len() - piece.played) as f64 * piece.step;
        }

        ahead / f64::from(self.settings.speed)
    }
}

// what is decoded
enum Source {
    Sound(Sound),
    Silence { at: f64, seconds: f64 },
}

impl Source {
    const SILENT_RATE: u32 = 8_000;

    fn open(path: &Path, silent_seconds: Option<f64>) -> Result<Self, String> {
        match (Sound::open(path), silent_seconds) {
            (Ok(sound), _) => Ok(Self::Sound(sound)),
            (Err(error), Some(seconds)) => {
                log::info!("a video plays without sound: {error}");

                Ok(Self::Silence { at: 0.0, seconds })
            }
            (Err(error), None) => Err(error),
        }
    }

    fn rate(&self) -> u32 {
        match self {
            Source::Sound(sound) => sound.rate,
            Source::Silence { .. } => Self::SILENT_RATE,
        }
    }

    fn seek(&mut self, seconds: f64) -> Result<(), String> {
        match self {
            Source::Sound(sound) => sound.seek(seconds),
            Source::Silence { at, .. } => {
                *at = seconds;

                Ok(())
            }
        }
    }

    fn read(&mut self) -> Option<Piece> {
        const PIECE_SECONDS: f64 = 0.1;

        match self {
            Source::Sound(sound) => sound.read(),
            Source::Silence { at, seconds } => {
                let start = *at;

                if start >= *seconds {
                    return None;
                }

                let count = PIECE_SECONDS * f64::from(Self::SILENT_RATE);
                *at += PIECE_SECONDS;

                Some(Piece {
                    at: start,
                    samples: vec![[0.0; 2]; count as usize],
                })
            }
        }
    }
}

fn play(path: &Path, silent_seconds: Option<f64>, shared: &Arc<Shared>) -> Result<(), String> {
    let mut source = Source::open(path, silent_seconds)?;
    let rate = source.rate();
    let mut stretch = Stretch::new(rate);

    if let Source::Sound(sound) = &source
        && silent_seconds.is_none()
    {
        shared.lock().seconds = sound.seconds;
    }

    let speaker = open_speaker(&source, shared, silent_seconds.is_some())?;
    let mut is_paused = true;

    loop {
        match shared.wait_for_order(is_paused) {
            Order::Stop => return Ok(()),
            Order::SetPaused(should_pause) => {
                speaker.set_paused(should_pause)?;
                is_paused = should_pause;
            }
            Order::Jump(seconds) => {
                stretch.forget();

                // a place that cannot be found is behind the end
                if source.seek(seconds).is_err() {
                    shared.lock().is_decoded = true;
                }
            }
            Order::Decode => {
                let piece = source.read();
                let mut now = shared.lock();

                // it belongs to the old place
                if now.wanted_place.is_some() {
                    continue;
                }

                let Some(piece) = piece else {
                    now.is_decoded = true;
                    continue;
                };

                let speed = now.settings.speed;
                let samples = stretch.add(piece.samples, speed);

                if !samples.is_empty() {
                    now.waiting.push_back(Waiting {
                        at: piece.at,
                        step: f64::from(speed) / f64::from(rate),
                        samples,
                        played: 0,
                    });
                }
            }
        }
    }
}

// a video plays on without a sound card
fn open_speaker(source: &Source, shared: &Arc<Shared>, is_video: bool) -> Result<Speaker, String> {
    let rate = source.rate();
    let fill = || {
        let shared = shared.clone();

        move |samples: &mut [Sample]| shared.fill(samples, rate)
    };

    if matches!(source, Source::Silence { .. }) {
        return Speaker::silent(rate, fill());
    }

    match Speaker::open(rate, fill()) {
        Err(error) if is_video => {
            log::warn!("failed to open the speaker: {error}");

            Speaker::silent(rate, fill())
        }
        speaker => speaker,
    }
}

// waits at most so long for something in a test
#[cfg(test)]
pub fn wait_until(is_done: impl Fn() -> bool) {
    for _ in 0..400 {
        if is_done() {
            return;
        }

        thread::sleep(std::time::Duration::from_millis(10));
    }

    panic!("it took too long");
}

#[cfg(test)]
mod tests {
    use super::super::movie::tests::sample;
    use super::*;
    use std::time::Duration;

    #[test]
    fn plays_in_time_to_the_end_and_again() {
        let started = Instant::now();
        let playback = Playback::start(sample("voice.ogg"), Settings::default());
        let position = playback.position();

        wait_until(|| position.seconds() > 0.3);
        assert!(started.elapsed().as_secs_f64() > 0.3);

        wait_until(|| playback.state() == State::Finished);
        assert!((position.seconds() - 1.0).abs() < 0.2, "{}", position.seconds());

        playback.play();
        assert!(position.seconds() < 0.1);
        wait_until(|| position.seconds() > 0.2);
    }

    #[test]
    fn a_pause_keeps_the_place() {
        let playback = Playback::start(sample("voice.ogg"), Settings::default());
        let position = playback.position();

        wait_until(|| position.seconds() > 0.1);
        playback.pause();

        let place = position.seconds();
        thread::sleep(Duration::from_millis(100));
        assert_eq!(position.seconds(), place);

        playback.seek(0.8);
        assert_eq!(position.seconds(), 0.8);
        assert_eq!(playback.state(), State::Paused);

        playback.play();
        wait_until(|| playback.state() == State::Finished);
    }

    #[test]
    fn twice_the_speed_takes_half_the_time() {
        let settings = Settings {
            speed: 2.0,
            ..Settings::default()
        };
        let playback = Playback::start(sample("clip.mp4"), settings);
        let started = Instant::now();

        wait_until(|| playback.state() == State::Finished);
        assert!(started.elapsed() < Duration::from_millis(1500));
    }

    #[test]
    fn only_a_video_can_be_silent() {
        let path = sample("sideways.mp4");
        let sound = Playback::start(path.clone(), Settings::default());
        wait_until(|| matches!(sound.state(), State::Failed(_)));

        let video = Playback::start_video(path, Settings::default(), 0.4);
        let position = video.position();
        wait_until(|| position.seconds() > 0.2);
        wait_until(|| video.state() == State::Finished);
    }
}
