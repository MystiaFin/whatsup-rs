// files come from strangers. whatever is in them, nothing may crash, hang or need much memory
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::movie::tests::sample;
use super::movie::{Movie, Step};
use super::sound::Sound;

const SAMPLES: [&str; 4] = ["voice.ogg", "tone.mp3", "clip.mp4", "sideways.mp4"];
const LONGEST: Duration = Duration::from_secs(5);

// always the same numbers, so a failure can be repeated
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;

        (self.0 % sides as u64) as usize
    }
}

fn damage(file: &mut Vec<u8>, dice: &mut Dice) {
    match dice.roll(4) {
        0 => file.truncate(dice.roll(file.len())),
        1 => {
            let place = dice.roll(file.len() - 4);
            file[place..place + 4].copy_from_slice(&[255; 4]);
        }
        2 => {
            for _ in 0..20 {
                let place = dice.roll(file.len());
                file[place] = dice.roll(256) as u8;
            }
        }
        // near the start stand the sizes of everything
        _ => {
            let place = dice.roll(file.len().min(1500));
            file[place] = dice.roll(256) as u8;
        }
    }
}

// what the app does with a file, the panic is caught there as well
fn play(path: &Path) {
    let started = Instant::now();

    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Ok(mut sound) = Sound::open(path) {
            while sound.read().is_some() && started.elapsed() < LONGEST {}

            let _ = sound.seek(0.5);
            sound.read();
        }
    }));

    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Ok(mut movie) = Movie::open(path) {
            while !matches!(movie.step(|_| Some((64, 64))), Ok(Step::End) | Err(_))
                && started.elapsed() < LONGEST
            {}
        }
    }));

    assert!(started.elapsed() < LONGEST, "{} hangs", path.display());
}

fn try_damaged(count: usize) {
    let mut dice = Dice(0x5eed);

    for name in SAMPLES {
        let whole = fs::read(sample(name)).unwrap();
        let path: PathBuf = std::env::temp_dir().join(format!("whatsup-rs-damaged-{name}"));

        for _ in 0..count {
            let mut file = whole.clone();
            damage(&mut file, &mut dice);
            fs::write(&path, &file).unwrap();

            play(&path);
        }
    }
}

#[test]
fn damaged_files_do_no_harm() {
    try_damaged(60);
}

#[test]
#[ignore = "takes a minute"]
fn many_damaged_files_do_no_harm() {
    try_damaged(5000);
}

#[test]
fn a_huge_video_is_refused_before_it_is_decoded() {
    let mut file = fs::read(sample("clip.mp4")).unwrap();
    let path = std::env::temp_dir().join("whatsup-rs-huge.mp4");

    // the width in the parameters, behind the profile and three short numbers
    let start = file.windows(4).position(|name| name == b"avcC").unwrap() + 4;
    file[start + 12..start + 20].fill(1);
    fs::write(&path, &file).unwrap();

    assert!(Movie::open(&path).is_err());
}
