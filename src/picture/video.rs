use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use image::RgbaImage;

use super::photo::{LARGEST_PHOTO, fill_place};
use super::{Frame, Frames, PhotoPlace, Player, SHORTEST_DELAY, ShownPhoto};
use crate::media::movie::{Movie, Step};

const LONGEST_DELAY: Duration = Duration::from_secs(2);
const LAST_DELAY: Duration = Duration::from_millis(100);

// a sharp still picture for the bubble
pub fn first_picture(
    path: PathBuf,
    place: PhotoPlace,
    stop: &AtomicBool,
) -> Result<ShownPhoto, String> {
    let mut movie = Movie::open(&path)?;
    let (_, picture) = read(&mut movie, place, stop)?.ok_or("the video has no pictures")?;

    Ok(fill_place(picture.into(), place))
}

// a short video without sound, it starts again at its end
pub async fn play_gif(path: PathBuf, place: PhotoPlace) -> Result<Player, String> {
    Player::start(move |stop| {
        let movie = Movie::open(&path)?;
        let frames = GifFrames {
            movie,
            place,
            stop: stop.clone(),
            next: None,
        };

        Ok(Box::new(frames) as Frames)
    })
    .await
}

struct GifFrames {
    movie: Movie,
    place: PhotoPlace,
    stop: Arc<AtomicBool>,
    // only the one after a picture tells how long it stays
    next: Option<(f64, RgbaImage)>,
}

impl GifFrames {
    fn read_next(&mut self) -> Result<Option<Frame>, String> {
        let current = match self.next.take() {
            Some(current) => Some(current),
            None => read(&mut self.movie, self.place, &self.stop)?,
        };
        let Some((at, picture)) = current else {
            return Ok(None);
        };

        self.next = read(&mut self.movie, self.place, &self.stop)?;

        let delay = match &self.next {
            Some((next_at, _)) => Duration::try_from_secs_f64(next_at - at).unwrap_or_default(),
            None => LAST_DELAY,
        };

        Ok(Some(Frame {
            handle: fill_place(picture.into(), self.place).handle,
            delay: delay.clamp(SHORTEST_DELAY, LONGEST_DELAY),
        }))
    }
}

impl Iterator for GifFrames {
    type Item = Result<Frame, String>;

    fn next(&mut self) -> Option<Self::Item> {
        self.read_next().transpose()
    }
}

// none at the end
fn read(
    movie: &mut Movie,
    place: PhotoPlace,
    stop: &AtomicBool,
) -> Result<Option<(f64, RgbaImage)>, String> {
    let room = room_for(place);

    while !stop.load(Ordering::Relaxed) {
        match movie.step(|_| Some(room))? {
            Step::Shown(picture) => return Ok(Some((picture.at, picture.pixels))),
            Step::Skipped => {}
            Step::End => return Ok(None),
        }
    }

    Err(String::from("nobody looks any more"))
}

// a bit more than the bubble needs, so the edges stay smooth when it is made to fit
fn room_for(place: PhotoPlace) -> (u32, u32) {
    const FULL: u32 = 1920;

    let side = match place {
        PhotoPlace::Bubble { scale, .. } => (LARGEST_PHOTO * scale * 1.5) as u32,
        PhotoPlace::Viewer => FULL,
    };

    (side, side)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::movie::tests::sample;
    use iced::futures::executor::block_on;
    use iced::widget::image::Handle;
    use std::time::Instant;

    const PLACE: PhotoPlace = PhotoPlace::Bubble {
        size: Some((64, 48)),
        scale: 1.0,
        is_shaded: false,
        is_round: false,
    };

    fn grey_of(handle: &Handle) -> u8 {
        let Handle::Rgba { width, height, pixels, .. } = handle else {
            panic!("expected pixels");
        };

        pixels[(width * (height / 2) + width / 2) as usize * 4]
    }

    #[test]
    fn the_first_picture_fills_the_bubble() {
        let stop = AtomicBool::new(false);
        let picture = first_picture(sample("clip.mp4"), PLACE, &stop).unwrap();
        assert_eq!((picture.width, picture.height), (330.0, 247.5));
        assert!(grey_of(&picture.handle) < 25);

        assert!(first_picture(sample("voice.ogg"), PLACE, &stop).is_err());

        stop.store(true, Ordering::Relaxed);
        assert!(first_picture(sample("clip.mp4"), PLACE, &stop).is_err());
    }

    #[test]
    fn a_gif_starts_again_at_its_end() {
        let mut player = block_on(play_gif(sample("clip.mp4"), PLACE)).unwrap();
        let mut now = Instant::now();
        let mut greys = Vec::new();

        // twenty pictures of a tenth of a second, seen one and a half times
        while greys.len() < 30 {
            let before = grey_of(&player.frame.handle);
            now = player.advance(now).unwrap();
            std::thread::sleep(Duration::from_millis(2));

            if grey_of(&player.frame.handle) != before {
                greys.push(before);
            }
        }

        assert!(greys[18] > 180 && greys[22] < 60, "{greys:?}");
    }
}
