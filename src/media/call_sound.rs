use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::sync::mpsc;
use std::thread;

use whatsapp_rust::async_channel::{Receiver, Sender, bounded};

use super::microphone::Microphone;
use super::sound::Sample;
use super::speaker::Speaker;

// what whatsapp takes and gives, with one channel
const RATE: u32 = 16_000;
const FRAME: usize = 960;
// frames that wait on their way, a call would rather lose some than fall behind
const WAITING: usize = 8;
const LONGEST_DELAY: usize = RATE as usize * 3 / 10;

const RING_RATE: u32 = 48_000;
const RING_SECONDS: f32 = 1.0;
const PAUSE_SECONDS: f32 = 2.0;
const RING_VOLUME: f32 = 0.12;

// the devices of a call are used until this is dropped
#[derive(Debug)]
pub struct Held {
    _let_go: mpsc::Sender<()>,
}

// from the microphone and to the speaker
pub struct CallSound {
    pub spoken: Receiver<Vec<i16>>,
    pub heard: Sender<Vec<i16>>,
    pub devices: Held,
}

impl CallSound {
    // waits for the system, so not on the thread that draws
    pub fn open() -> Result<Self, String> {
        let (spoken_in, spoken) = bounded(WAITING);
        let (heard, heard_out) = bounded(WAITING);
        let (opened, result) = mpsc::channel();

        let devices = hold(move || {
            let devices = open_devices(spoken_in, heard_out);
            let (devices, answer) = match devices {
                Ok(devices) => (Some(devices), Ok(())),
                Err(error) => (None, Err(error)),
            };

            let _ = opened.send(answer);

            devices
        })?;

        result.recv().map_err(|error| error.to_string())??;

        Ok(Self {
            spoken,
            heard,
            devices,
        })
    }
}

fn open_devices(
    spoken: Sender<Vec<i16>>,
    heard: Receiver<Vec<i16>>,
) -> Result<(Microphone, Speaker), String> {
    let mut frames = Frames::default();
    let microphone = Microphone::open(RATE, move |samples| {
        for frame in frames.add(samples) {
            let _ = spoken.try_send(frame);
        }
    })?;

    let mut waiting = VecDeque::new();
    let speaker = Speaker::open(RATE, move |samples| {
        while let Ok(frame) = heard.try_recv() {
            waiting.extend(frame);
        }

        play(&mut waiting, samples);
    })?;
    speaker.set_paused(false)?;

    Ok((microphone, speaker))
}

// makes pieces of the one size a call takes
#[derive(Default)]
struct Frames {
    rest: Vec<i16>,
}

impl Frames {
    fn add(&mut self, samples: &[f32]) -> Vec<Vec<i16>> {
        for sample in samples {
            let loudest = f32::from(i16::MAX);

            self.rest.push((sample.clamp(-1.0, 1.0) * loudest) as i16);
        }

        let whole = self.rest.len() / FRAME * FRAME;
        let ready: Vec<i16> = self.rest.drain(..whole).collect();

        ready.chunks(FRAME).map(<[i16]>::to_vec).collect()
    }
}

fn play(waiting: &mut VecDeque<i16>, samples: &mut [Sample]) {
    // the newest is worth more than everything that was said
    let most = LONGEST_DELAY + samples.len();
    let late = waiting.len().saturating_sub(most);
    waiting.drain(..late);

    for sample in samples {
        let value = f32::from(waiting.pop_front().unwrap_or(0)) / f32::from(i16::MAX);

        *sample = [value; 2];
    }
}

// a tone that comes again and again until it is dropped
pub fn ring() -> Option<Held> {
    let ringing = hold(|| {
        let mut place = 0;
        let speaker = Speaker::open(RING_RATE, move |samples| {
            for sample in samples {
                *sample = [ring_at(place); 2];
                place += 1;
            }
        });

        let started = speaker.and_then(|speaker| {
            speaker.set_paused(false)?;

            Ok(speaker)
        });

        // a call without it is still a call
        started
            .inspect_err(|error| log::warn!("failed to ring: {error}"))
            .ok()
    });

    ringing.ok()
}

fn ring_at(place: u64) -> f32 {
    let round = ((RING_SECONDS + PAUSE_SECONDS) * RING_RATE as f32) as u64;
    let seconds = (place % round) as f32 / RING_RATE as f32;

    if seconds >= RING_SECONDS {
        return 0.0;
    }

    // it would crack without a soft start and end
    let edge = f32::min(seconds, RING_SECONDS - seconds) * 50.0;
    let tone = (seconds * 440.0 * TAU).sin() + (seconds * 480.0 * TAU).sin();

    tone / 2.0 * RING_VOLUME * edge.min(1.0)
}

// devices stay on the thread that opened them
fn hold<T>(open: impl FnOnce() -> Option<T> + Send + 'static) -> Result<Held, String> {
    let (let_go, gone) = mpsc::channel::<()>();

    thread::Builder::new()
        .name("call sound".into())
        .spawn(move || {
            let _devices = open();
            // ends with an error as soon as the other side is dropped
            let _ = gone.recv();
        })
        .map_err(|error| error.to_string())?;

    Ok(Held { _let_go: let_go })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_microphone_is_cut_into_whole_frames() {
        let mut frames = Frames::default();

        assert!(frames.add(&[0.5; 900]).is_empty());

        let ready = frames.add(&[2.0; 1100]);
        assert_eq!(ready.len(), 2);
        assert!(ready.iter().all(|frame| frame.len() == FRAME));
        assert_eq!(ready[1][FRAME - 1], i16::MAX);
        assert_eq!(frames.rest.len(), 80);
    }

    #[test]
    fn late_sound_is_left_out_and_missing_sound_is_silence() {
        let mut waiting: VecDeque<i16> = (0..20_000).collect();
        let mut samples = [[0.0; 2]; 100];

        play(&mut waiting, &mut samples);
        assert_eq!(waiting.len(), LONGEST_DELAY);

        waiting.clear();
        play(&mut waiting, &mut samples);
        assert_eq!(samples, [[0.0; 2]; 100]);
    }

    #[test]
    fn it_rings_and_is_quiet_in_turn() {
        assert!((0..RING_RATE as u64).any(|place| ring_at(place) > 0.05));
        assert_eq!(ring_at(RING_RATE as u64 * 2), 0.0);
    }
}
