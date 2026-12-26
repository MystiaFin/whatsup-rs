use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::microphone::Microphone;
use super::ogg;
use super::opus::{Encoder, FRAME, RATE};

// half an hour, nobody wants to send more by accident
const MOST_FRAMES: usize = 30 * 60 * RATE as usize / FRAME;
// what whatsapp draws, from 0 to 100
const WAVE_LENGTH: usize = 64;
const HIGHEST_WAVE: f32 = 100.0;

// a voice message while it is spoken. dropping it lets go of the microphone
pub struct Recording {
    taken: Arc<Mutex<Taken>>,
    // none only in tests
    microphone: Option<Microphone>,
}

// ready to be sent
#[derive(Debug, Clone, PartialEq)]
pub struct Voice {
    pub file: Vec<u8>,
    pub seconds: u32,
    pub wave: Vec<u8>,
}

// encoded right away, so a long message needs little memory
struct Taken {
    encoder: Encoder,
    // less than a frame
    rest: Vec<f32>,
    packets: Vec<Vec<u8>>,
    // of each frame
    loudness: Vec<f32>,
    problem: Option<String>,
}

impl Recording {
    // waits for the system, so not on the thread that draws
    pub fn start() -> Result<Self, String> {
        let taken = Arc::new(Mutex::new(Taken::new()?));
        let inside = taken.clone();
        let microphone = Microphone::open(RATE, move |samples| lock(&inside).add(samples))?;

        Ok(Self {
            taken,
            microphone: Some(microphone),
        })
    }

    #[cfg(test)]
    pub fn made_up(samples: &[f32]) -> Self {
        let mut taken = Taken::new().unwrap();
        taken.add(samples);

        Self {
            taken: Arc::new(Mutex::new(taken)),
            microphone: None,
        }
    }

    pub fn seconds(&self) -> u32 {
        lock(&self.taken).seconds()
    }

    // the newest part, from 0 to 1
    pub fn loudness(&self, count: usize) -> Vec<f32> {
        let taken = lock(&self.taken);
        let start = taken.loudness.len().saturating_sub(count);

        taken.loudness[start..].to_vec()
    }

    pub fn finish(&mut self) -> Result<Voice, String> {
        self.microphone = None;

        lock(&self.taken).finish()
    }
}

fn lock(taken: &Mutex<Taken>) -> MutexGuard<'_, Taken> {
    taken.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Taken {
    fn new() -> Result<Self, String> {
        Ok(Self {
            encoder: Encoder::new()?,
            rest: Vec::new(),
            packets: Vec::new(),
            loudness: Vec::new(),
            problem: None,
        })
    }

    fn add(&mut self, samples: &[f32]) {
        self.rest.extend(samples);

        while let Some(frame) = self.rest.first_chunk::<FRAME>() {
            if self.packets.len() >= MOST_FRAMES || self.problem.is_some() {
                self.rest.clear();
                return;
            }

            match self.encoder.encode(frame) {
                Ok(packet) => self.packets.push(packet),
                Err(problem) => self.problem = Some(problem),
            }

            self.loudness.push(measure(frame));
            self.rest.drain(..FRAME);
        }
    }

    fn seconds(&self) -> u32 {
        (self.packets.len() * FRAME) as u32 / RATE
    }

    fn finish(&self) -> Result<Voice, String> {
        if let Some(problem) = &self.problem {
            return Err(problem.clone());
        }

        if self.packets.is_empty() {
            return Err(String::from("the microphone gave no sound"));
        }

        Ok(Voice {
            file: ogg::write(&self.packets),
            seconds: self.seconds().max(1),
            wave: draw_wave(&self.loudness),
        })
    }
}

fn measure(frame: &[f32]) -> f32 {
    let mut total = 0.0;

    for sample in frame {
        total += sample * sample;
    }

    (total / frame.len() as f32).sqrt()
}

// the loudest part reaches the top
fn draw_wave(loudness: &[f32]) -> Vec<u8> {
    let loudest = loudness.iter().copied().fold(1e-4, f32::max);
    let mut wave = Vec::new();

    for place in 0..WAVE_LENGTH {
        let start = place * loudness.len() / WAVE_LENGTH;
        let end = usize::max((place + 1) * loudness.len() / WAVE_LENGTH, start + 1);
        let part = &loudness[start..usize::min(end, loudness.len())];
        let highest = part.iter().copied().fold(0.0, f32::max);

        wave.push((highest / loudest * HIGHEST_WAVE).round() as u8);
    }

    wave
}

#[cfg(test)]
mod tests {
    use super::super::sound::Sound;
    use super::*;

    #[test]
    fn a_recording_can_be_played() {
        let mut taken = Taken::new().unwrap();
        let mut spoken = Vec::new();

        // quiet first, then loud
        for place in 0..RATE * 3 {
            let volume = if place < RATE { 0.1 } else { 0.5 };
            let angle = place as f32 * 300.0 * std::f32::consts::TAU / RATE as f32;

            spoken.push(angle.sin() * volume);
        }

        for samples in spoken.chunks(777) {
            taken.add(samples);
        }

        let voice = taken.finish().unwrap();
        assert_eq!(voice.seconds, 3);
        assert_eq!(voice.wave.len(), 64);
        assert!(voice.wave[5] < 30 && voice.wave[40] > 80, "{:?}", voice.wave);

        let path = std::env::temp_dir().join("whatsup-rs-test-voice.ogg");
        std::fs::write(&path, &voice.file).unwrap();

        let mut sound = Sound::open(&path).unwrap();
        let mut count = 0;
        let mut loudest = 0.0;

        while let Some(piece) = sound.read() {
            count += piece.samples.len();

            for [left, _] in piece.samples {
                loudest = f32::max(loudest, left);
            }
        }

        assert!((count as f32 / RATE as f32 - 3.0).abs() < 0.1, "{count}");
        assert!((0.4..0.6).contains(&loudest), "{loudest}");
    }

    #[test]
    fn a_very_short_wave_has_all_its_bars() {
        assert_eq!(draw_wave(&[0.2]), [100; 64]);
        assert_eq!(draw_wave(&[0.0; 100]), [0; 64]);
    }
}
