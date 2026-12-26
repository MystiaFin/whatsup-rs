mod paint;
mod parameters;
mod track;

use std::collections::VecDeque;
use std::fs::File;
use std::path::Path;

use image::RgbaImage;
use openh264::OpenH264API;
use openh264::decoder::{Decoder, DecoderConfig, Flush};

use self::paint::paint;
use self::track::{Track, Turn};

// a damaged part is skipped, a file that is nothing but damaged is given up. these are
// the samples in a row that give no picture, a good file has at most 16 of them
const MOST_SKIPPED: usize = 60;
const MOST_SKIPPED_BYTES: u64 = 32 * 1024 * 1024;

// the pictures of a video, one after the other
pub struct Movie {
    file: File,
    track: Track,
    decoder: Decoder,
    // the next sample for the decoder
    next: usize,
    // the decoder gives pictures back in the order they are shown, these are their times
    waiting: Vec<f64>,
    // after a jump, the ones before it are only needed for decoding
    starts_at: f64,
    // since the last picture that could be decoded
    skipped: usize,
    skipped_bytes: u64,
    // from the end of the video
    last: VecDeque<Picture>,
}

// ready to be drawn
pub struct Picture {
    // in seconds
    pub at: f64,
    pub pixels: RgbaImage,
}

impl Movie {
    pub fn open(path: &Path) -> Result<Self, String> {
        let mut file = File::open(path).map_err(|error| error.to_string())?;
        let track = Track::read(&mut file)?;
        let decoder = start_decoder(&track)?;

        Ok(Self {
            file,
            track,
            decoder,
            next: 0,
            waiting: Vec::new(),
            starts_at: 0.0,
            skipped: 0,
            skipped_bytes: 0,
            last: VecDeque::new(),
        })
    }

    pub fn size(&self) -> (u32, u32) {
        self.track.size
    }

    pub fn seconds(&self) -> f64 {
        self.track.seconds()
    }

    pub fn seek(&mut self, seconds: f64) -> Result<(), String> {
        self.decoder = start_decoder(&self.track)?;
        self.next = self.track.start_for(seconds);
        self.waiting.clear();
        self.last.clear();
        self.starts_at = seconds;

        Ok(())
    }

    // jumps when the clock is already past the next picture that needs no other
    pub fn catch_up(&mut self, seconds: f64) -> Result<(), String> {
        if self.track.start_for(seconds) > self.next {
            self.seek(seconds)?;
        }

        Ok(())
    }

    // the room is asked for each picture, none for one that nobody wants to see
    pub fn step(&mut self, room: impl Fn(f64) -> Option<(u32, u32)>) -> Result<Step, String> {
        let Some(sample) = self.track.samples.get(self.next).copied() else {
            return Ok(self.finish(room));
        };

        self.next += 1;
        self.skipped += 1;
        self.skipped_bytes += u64::from(sample.size);

        if self.skipped > MOST_SKIPPED || self.skipped_bytes > MOST_SKIPPED_BYTES {
            return Err(String::from("the pictures of the video are damaged"));
        }

        let bytes = sample.read(&mut self.file)?;
        let bytes = self.track.parameters.mark_pieces(&bytes);

        self.waiting.push(sample.at);

        let decoded = match self.decoder.decode(&bytes) {
            Ok(decoded) => decoded,
            Err(_) => {
                take_first(&mut self.waiting);

                return Ok(Step::Skipped);
            }
        };

        let Some(decoded) = decoded else {
            return Ok(Step::Skipped);
        };

        self.skipped = 0;
        self.skipped_bytes = 0;

        let at = take_first(&mut self.waiting);

        if at < self.starts_at {
            return Ok(Step::Skipped);
        }

        Ok(match room(at) {
            Some(room) => Step::Shown(Picture {
                at,
                pixels: paint(&decoded, self.track.turn, room),
            }),
            None => Step::Skipped,
        })
    }

    // the last ones are still in the decoder
    fn finish(&mut self, room: impl Fn(f64) -> Option<(u32, u32)>) -> Step {
        if !self.waiting.is_empty() {
            for decoded in self.decoder.flush_remaining().unwrap_or_default() {
                let at = take_first(&mut self.waiting);

                if at < self.starts_at {
                    continue;
                }

                if let Some(room) = room(at) {
                    let pixels = paint(&decoded, self.track.turn, room);

                    self.last.push_back(Picture { at, pixels });
                }
            }

            self.waiting.clear();
        }

        self.last.pop_front().map_or(Step::End, Step::Shown)
    }
}

pub enum Step {
    Shown(Picture),
    // decoded, but it is not shown
    Skipped,
    End,
}

fn start_decoder(track: &Track) -> Result<Decoder, String> {
    // it would mix up the order otherwise
    let config = DecoderConfig::new().flush_after_decode(Flush::NoFlush);
    let mut decoder = Decoder::with_api_config(OpenH264API::from_source(), config)
        .map_err(|error| error.to_string())?;

    decoder
        .decode(&track.parameters.bytes)
        .map_err(|error| error.to_string())?;

    Ok(decoder)
}

fn take_first(times: &mut Vec<f64>) -> f64 {
    let mut first = 0;

    for (place, time) in times.iter().enumerate() {
        if *time < times[first] {
            first = place;
        }
    }

    if times.is_empty() {
        return 0.0;
    }

    times.swap_remove(first)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::path::PathBuf;

    pub fn sample(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src/media/samples").join(name)
    }

    fn read_all(movie: &mut Movie) -> Vec<Picture> {
        let mut pictures = Vec::new();

        loop {
            match movie.step(|_| Some((64, 64))).unwrap() {
                Step::Shown(picture) => pictures.push(picture),
                Step::Skipped => {}
                Step::End => return pictures,
            }
        }
    }

    #[test]
    fn pictures_come_in_the_order_they_are_shown() {
        let mut movie = Movie::open(&sample("clip.mp4")).unwrap();
        let pictures = read_all(&mut movie);
        assert_eq!(pictures.len(), 20);

        // each one is a bit brighter than the one before
        for (place, picture) in pictures.iter().enumerate() {
            let expected = 16.0 + place as f32 * 10.0;
            let grey = f32::from(picture.pixels.get_pixel(32, 24)[1]);

            assert_eq!(picture.pixels.dimensions(), (64, 48));
            assert!((picture.at - place as f64 * 0.1).abs() < 0.001, "{}", picture.at);
            assert!((grey - expected).abs() < 5.0, "{place}: {grey}");
        }
    }

    #[test]
    fn a_jump_shows_what_is_there_at_that_time() {
        let mut movie = Movie::open(&sample("clip.mp4")).unwrap();
        movie.seek(1.45).unwrap();

        let first = &read_all(&mut movie)[0];
        assert!((first.at - 1.5).abs() < 0.001, "{}", first.at);
    }

    #[test]
    fn a_sideways_video_is_turned_upright() {
        let mut movie = Movie::open(&sample("sideways.mp4")).unwrap();

        assert_eq!(read_all(&mut movie)[0].pixels.dimensions(), (48, 64));
    }

    // time to decode, not a real test
    #[test]
    #[ignore]
    fn measure() {
        for name in ["baseline", "main", "high"] {
            let folder = std::env::var("MEASURED").unwrap();
            let path = PathBuf::from(folder).join(format!("{name}.mp4"));
            let started = std::time::Instant::now();
            let mut movie = Movie::open(&path).unwrap();
            let mut count = 0;

            loop {
                match movie.step(|_| Some((1280, 720))).unwrap() {
                    Step::Shown(_) => count += 1,
                    Step::Skipped => {}
                    Step::End => break,
                }
            }

            println!("{name}: {count} pictures of {} in {:?}", movie.track.samples.len(), started.elapsed());
        }
    }

    // tables can point at the same bytes again and again, that would take hours
    fn steps_until_given_up(size: u32, file: Option<File>) -> usize {
        let mut movie = Movie::open(&sample("clip.mp4")).unwrap();
        let mut useless = movie.track.samples[0];
        useless.size = size;
        movie.track.samples = vec![useless; 2000];
        movie.file = file.unwrap_or(movie.file);

        for count in 0..2000 {
            if movie.step(|_| Some((64, 64))).is_err() {
                return count;
            }
        }

        panic!("it never gave up");
    }

    #[test]
    fn samples_without_a_picture_are_given_up() {
        assert!(steps_until_given_up(0, None) <= MOST_SKIPPED);
    }

    #[test]
    fn big_samples_without_a_picture_are_given_up_earlier() {
        const SIZE: u32 = 8 * 1024 * 1024;

        let path = std::env::temp_dir().join(format!("whatsup-rs-zeros-{}", std::process::id()));
        std::fs::File::create(&path).unwrap().set_len(u64::from(SIZE) * 2).unwrap();
        let file = File::open(&path).unwrap();
        std::fs::remove_file(path).unwrap();

        assert!(steps_until_given_up(SIZE, Some(file)) <= 4);
    }
}
