use std::fs::File;
use std::path::{Path, PathBuf};

use symphonia::core::codecs::audio::well_known::CODEC_ID_OPUS;
use symphonia::core::codecs::audio::{AudioCodecParameters, AudioDecoder, AudioDecoderOptions};
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::packet::Packet;
use symphonia::core::units::{Time, TimeBase};

use super::opus;

// packets in a row without any sound. what follows is only a longer video, or damaged
const LONGEST_GAP: usize = 1000;
// other values are only in damaged files
const RATES: std::ops::RangeInclusive<u32> = 8_000..=96_000;

// left and right
pub type Sample = [f32; 2];

// the sound of a file, piece by piece
pub struct Sound {
    reader: Box<dyn FormatReader>,
    track: u32,
    clock: TimeBase,
    decoder: Decoder,
    pub rate: u32,
    // none when the file does not say it
    pub seconds: Option<f64>,
    // after a jump, what comes before it is thrown away
    starts_at: f64,

    path: PathBuf,
    // a reader that came to the end cannot go back
    is_over: bool,
}

pub struct Piece {
    // in seconds
    pub at: f64,
    pub samples: Vec<Sample>,
}

enum Decoder {
    Opus(opus::Decoder),
    Other(Box<dyn AudioDecoder>),
}

impl Sound {
    pub fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|error| error.to_string())?;
        let source = MediaSourceStream::new(Box::new(file), Default::default());

        let reader = symphonia::default::get_probe()
            .probe(
                &Hint::new(),
                source,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(|error| error.to_string())?;

        let track = reader
            .default_track(TrackType::Audio)
            .ok_or("there is no sound in the file")?;
        let parameters = track
            .codec_params
            .as_ref()
            .and_then(|parameters| parameters.audio())
            .ok_or("the sound has no codec")?;

        let decoder = start_decoder(parameters)?;
        let rate = match decoder {
            Decoder::Opus(_) => opus::RATE,
            Decoder::Other(_) => parameters.sample_rate.unwrap_or(0),
        };

        if !RATES.contains(&rate) {
            return Err(format!("the sound has {rate} samples per second"));
        }

        let clock = track.time_base.ok_or("the sound has no clock")?;
        let length = track.duration.and_then(|length| length.get().try_into().ok());
        let seconds = length
            .and_then(|length| clock.calc_time(length))
            .map(|time| time.as_secs_f64());

        Ok(Self {
            track: track.id,
            clock,
            decoder,
            rate,
            seconds,
            starts_at: 0.0,
            path: path.to_path_buf(),
            is_over: false,
            reader,
        })
    }

    pub fn seek(&mut self, seconds: f64) -> Result<(), String> {
        if self.is_over {
            *self = Self::open(&self.path)?;
        }

        let time = Time::try_from_secs_f64(seconds).ok_or("this is not a time")?;
        let target = SeekTo::Time {
            time,
            track_id: Some(self.track),
        };

        self.reader
            .seek(SeekMode::Accurate, target)
            .map_err(|error| error.to_string())?;
        self.starts_at = seconds;

        match &mut self.decoder {
            Decoder::Opus(decoder) => *decoder = opus::Decoder::new()?,
            Decoder::Other(decoder) => decoder.reset(),
        }

        Ok(())
    }

    // none at the end
    pub fn read(&mut self) -> Option<Piece> {
        for _ in 0..LONGEST_GAP {
            // a file that is cut off ends where it is cut
            let Ok(Some(packet)) = self.reader.next_packet() else {
                break;
            };

            if packet.track_id != self.track {
                continue;
            }

            let Some(samples) = self.decode(&packet) else {
                continue;
            };

            let at = self.clock.calc_time_saturating(packet.pts).as_secs_f64();
            let end = at + samples.len() as f64 / f64::from(self.rate);

            if end > self.starts_at && !samples.is_empty() {
                return Some(Piece { at, samples });
            }
        }

        self.is_over = true;

        None
    }

    // none for a damaged one
    fn decode(&mut self, packet: &Packet) -> Option<Vec<Sample>> {
        match &mut self.decoder {
            Decoder::Opus(decoder) => {
                let samples = decoder.decode(&packet.data).ok()?;

                Some(to_two_channels(&samples, 2))
            }
            Decoder::Other(decoder) => {
                let decoded = decoder.decode(packet).ok()?;
                let mut samples: Vec<f32> = Vec::new();

                // it can differ from what the file said at its start
                if decoded.spec().rate() != self.rate {
                    return None;
                }

                decoded.copy_to_vec_interleaved(&mut samples);

                Some(to_two_channels(&samples, decoded.spec().channels().count()))
            }
        }
    }
}

fn start_decoder(parameters: &AudioCodecParameters) -> Result<Decoder, String> {
    if parameters.codec == CODEC_ID_OPUS {
        return Ok(Decoder::Opus(opus::Decoder::new()?));
    }

    symphonia::default::get_codecs()
        .make_audio_decoder(parameters, &AudioDecoderOptions::default())
        .map(Decoder::Other)
        .map_err(|error| error.to_string())
}

fn to_two_channels(samples: &[f32], channel_count: usize) -> Vec<Sample> {
    // the voices of a film are in the middle
    const MIDDLE: f32 = 0.7;

    let mut pairs = Vec::with_capacity(samples.len() / channel_count.max(1));

    for sample in samples.chunks_exact(channel_count.max(1)) {
        pairs.push(match *sample {
            [only] => [only, only],
            [left, right] => [left, right],
            [left, right, middle, ..] => [left + middle * MIDDLE, right + middle * MIDDLE],
            [] => continue,
        });
    }

    pairs
}

#[cfg(test)]
mod tests {
    use super::super::movie::tests::sample;
    use super::*;

    fn read_all(sound: &mut Sound) -> (f64, usize) {
        let mut first = None;
        let mut count = 0;

        while let Some(piece) = sound.read() {
            first.get_or_insert(piece.at);
            count += piece.samples.len();

            // it must not be silent, and not louder than possible
            assert!(piece.samples.iter().flatten().all(|sample| sample.abs() < 1.5));
        }

        (first.expect("there is no sound"), count)
    }

    #[test]
    fn reads_what_whatsapp_sends() {
        for (name, rate, seconds) in [
            ("voice.ogg", 48_000, 1.0),
            ("tone.mp3", 22_050, 1.0),
            ("clip.mp4", 16_000, 2.0),
        ] {
            let mut sound = Sound::open(&sample(name)).unwrap();
            assert_eq!(sound.rate, rate, "{name}");

            let (first, count) = read_all(&mut sound);
            let length = count as f64 / f64::from(rate);
            assert!(first < 0.1, "{name} starts at {first}");
            assert!((length - seconds).abs() < 0.2, "{name} lasts {length}");

            sound.seek(seconds / 2.0).unwrap();

            let (first, _) = read_all(&mut sound);
            assert!((first - seconds / 2.0).abs() < 0.1, "{name} goes on at {first}");
        }
    }
}
