mod gif;
mod packed;
mod photo;
mod player;
mod source;
mod video;

pub use photo::{PhotoPlace, ShownPhoto, decode_photo, decode_quoted, decode_square, decode_thumbnail, decode_tile, fit_photo};
pub use player::Player;
pub use video::{first_picture, play_gif};

use std::io::{BufReader, Cursor};
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use iced::widget::image::Handle;
use image::codecs::webp::WebPDecoder;
use image::imageops::FilterType;
use image::{
    AnimationDecoder, DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, RgbaImage,
};

use gif::GifFrames;
use source::Source;

// Webp and still pictures cannot be read in pieces, they need all of their size in memory.
// A small file can claim a huge one, so this is checked before decoding.
const LONGEST_SIDE: u32 = 2048;
const STICKER_SIDE: u32 = 256;
const AVATAR_SIDE: u32 = 96;
// 200 on a screen that shows twice as many pixels
const LARGE_AVATAR_SIDE: u32 = 400;

const SHORTEST_DELAY: Duration = Duration::from_millis(20);

#[derive(Debug, Clone)]
pub struct Frame {
    pub handle: Handle,
    pub delay: Duration,
}

// Each one is decoded when it is asked for.
type Frames = Box<dyn Iterator<Item = Result<Frame, String>>>;

// The picture itself, or the start of an animation.
pub fn decode_first(file: Vec<u8>) -> Result<Frame, String> {
    let mut frames = open(file.into(), Arc::default())?;

    frames.next().ok_or("the picture is empty")?
}

// One frame for a still picture, more for an animation. The flag ends it early.
fn open(file: Arc<[u8]>, stop: Arc<AtomicBool>) -> Result<Frames, String> {
    let format = image::guess_format(&file).map_err(|error| error.to_string())?;
    let source = Source::new(file.clone(), stop);

    if format == ImageFormat::Gif {
        return Ok(Box::new(GifFrames::new(source)?));
    }

    if format == ImageFormat::WebP {
        let decoder =
            WebPDecoder::new(BufReader::new(source)).map_err(|error| error.to_string())?;
        check_size(&decoder, &file, LONGEST_SIDE)?;

        // asking a still webp for its frames panics
        if decoder.has_animation() {
            let frames = decoder.into_frames().map(|frame| {
                let frame = frame.map_err(|error| error.to_string())?;

                Ok(to_frame(frame.buffer(), frame.delay().into()))
            });

            return Ok(Box::new(frames));
        }
    }

    let picture = decode_still(&file, LONGEST_SIDE)?.into_rgba8();
    let frame = to_frame(&picture, Duration::ZERO);

    Ok(Box::new(std::iter::once(Ok(frame))))
}

// A small circle from the middle.
pub fn decode_avatar(bytes: &[u8]) -> Result<Handle, String> {
    decode_circle(bytes, AVATAR_SIDE)
}

pub fn decode_large_avatar(bytes: &[u8]) -> Result<Handle, String> {
    decode_circle(bytes, LARGE_AVATAR_SIDE)
}

pub fn decode_within(bytes: &[u8], longest_side: u32) -> Result<Handle, String> {
    let picture = decode_still(bytes, LONGEST_SIDE)?;

    // a small picture does not get larger
    if picture.width().max(picture.height()) <= longest_side {
        return Ok(to_handle(picture.into_rgba8()));
    }

    Ok(to_handle(picture.thumbnail(longest_side, longest_side).into_rgba8()))
}

fn decode_circle(bytes: &[u8], side: u32) -> Result<Handle, String> {
    let picture = decode_still(bytes, LONGEST_SIDE)?;
    let filled = fill(&picture, side, side);
    let mut circle = filled.into_rgba8();

    round_corners(&mut circle, side as f32 / 2.0);

    Ok(to_handle(circle))
}

// the middle of a picture in exactly this size. cut before it is resized: the other way
// round, a line of a single pixel would first grow to a picture of several gigabytes
fn fill(picture: &DynamicImage, width: u32, height: u32) -> DynamicImage {
    let (cut_width, cut_height) = cut_to_shape((picture.width(), picture.height()), (width, height));
    let left = (picture.width() - cut_width) / 2;
    let top = (picture.height() - cut_height) / 2;

    picture
        .crop_imm(left, top, cut_width, cut_height)
        .resize_exact(width, height, FilterType::Triangle)
}

// the largest part with the shape that is wanted, at least one pixel
fn cut_to_shape((width, height): (u32, u32), (wanted_width, wanted_height): (u32, u32)) -> (u32, u32) {
    let same_shape = |side: u32, from: u32, to: u32| {
        let other_side = u64::from(side) * u64::from(to) / u64::from(from.max(1));

        u32::try_from(other_side).unwrap_or(u32::MAX).max(1)
    };

    (
        u32::min(width, same_shape(height, wanted_height, wanted_width)),
        u32::min(height, same_shape(width, wanted_width, wanted_height)),
    )
}

fn to_handle(picture: RgbaImage) -> Handle {
    Handle::from_rgba(picture.width(), picture.height(), picture.into_raw())
}

// The renderer draws pictures with square corners only.
fn round_corners(picture: &mut RgbaImage, radius: f32) {
    let (width, height) = (picture.width() as f32, picture.height() as f32);

    for (x, y, pixel) in picture.enumerate_pixels_mut() {
        // the middle of the pixel, counted from the closest corner
        let across = (x as f32 + 0.5).min(width - x as f32 - 0.5);
        let down = (y as f32 + 0.5).min(height - y as f32 - 0.5);

        if across >= radius || down >= radius {
            continue;
        }

        let distance = (radius - across).hypot(radius - down);
        let covered = (radius - distance + 0.5).clamp(0.0, 1.0);

        pixel.0[3] = (f32::from(pixel.0[3]) * covered).round() as u8;
    }
}

fn decode_still(bytes: &[u8], longest: u32) -> Result<DynamicImage, String> {
    let mut limits = Limits::no_limits();
    // the picture and what the decoder needs besides it
    limits.max_alloc = Some(3 * 4 * u64::from(longest).pow(2));

    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| error.to_string())?;
    reader.limits(limits);

    let mut decoder = reader.into_decoder().map_err(|error| error.to_string())?;
    check_size(&decoder, bytes, longest)?;

    // phones store photos sideways and note the rotation in the file
    let orientation = decoder.orientation().map_err(|error| error.to_string())?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(|error| error.to_string())?;
    picture.apply_orientation(orientation);

    Ok(picture)
}

fn check_size(decoder: &impl ImageDecoder, bytes: &[u8], longest: u32) -> Result<(), String> {
    let (width, height) = decoder.dimensions();

    if width.max(height) > longest {
        return Err(format!("the picture is too big: {width}x{height}"));
    }

    // lossy pictures inside a webp repeat their size. the decoder makes room for that one
    // before it notices that it does not match, up to 400 MB
    for part in bytes.windows(18) {
        let is_lossy_picture = part.starts_with(b"VP8 ") && part[11..14] == [0x9d, 0x01, 0x2a];

        if !is_lossy_picture {
            continue;
        }

        let inner_width = u16::from_le_bytes([part[14], part[15]]) & 0x3fff;
        let inner_height = u16::from_le_bytes([part[16], part[17]]) & 0x3fff;

        if u32::from(inner_width) > width || u32::from(inner_height) > height {
            return Err("a picture inside the file is bigger than the file says".into());
        }
    }

    Ok(())
}

fn to_frame(picture: &RgbaImage, delay: Duration) -> Frame {
    let is_too_big = picture.width().max(picture.height()) > STICKER_SIDE;

    let small = if is_too_big {
        shrink(picture)
    } else {
        picture.clone()
    };

    Frame {
        handle: to_handle(small),
        delay: delay.max(SHORTEST_DELAY),
    }
}

fn shrink(picture: &RgbaImage) -> RgbaImage {
    let longest = picture.width().max(picture.height());
    let width = (picture.width() * STICKER_SIDE / longest).max(1);
    let height = (picture.height() * STICKER_SIDE / longest).max(1);

    let columns = split_evenly(picture.width(), width);
    let rows = split_evenly(picture.height(), height);
    let mut small = RgbaImage::new(width, height);

    for (row, line) in rows.iter().zip(small.rows_mut()) {
        for (column, pixel) in columns.iter().zip(line) {
            pixel.0 = average(picture, column, row);
        }
    }

    small
}

// which of the big ones each of the small ones stands for
fn split_evenly(big: u32, small: u32) -> Vec<Range<usize>> {
    let edge = |place: u32| (place * big / small) as usize;

    (0..small).map(|place| edge(place)..edge(place + 1)).collect()
}

// see-through pixels are often black, unweighted they leave a dark edge
fn average(picture: &RgbaImage, columns: &Range<usize>, rows: &Range<usize>) -> [u8; 4] {
    let line_length = picture.width() as usize * 4;
    let mut colors = [0_u32; 3];
    let mut total_alpha = 0;

    for row in rows.clone() {
        let start = row * line_length;
        let line = &picture.as_raw()[start + columns.start * 4..start + columns.end * 4];

        for pixel in line.as_chunks::<4>().0 {
            let alpha = u32::from(pixel[3]);

            colors[0] += u32::from(pixel[0]) * alpha;
            colors[1] += u32::from(pixel[1]) * alpha;
            colors[2] += u32::from(pixel[2]) * alpha;
            total_alpha += alpha;
        }
    }

    if total_alpha == 0 {
        return [0; 4];
    }

    let [red, green, blue] = colors.map(|color| (color / total_alpha) as u8);
    let count = (columns.len() * rows.len()) as u32;

    [red, green, blue, (total_alpha / count) as u8]
}

#[cfg(test)]
pub mod tests {
    use super::gif::tests::huge_frame;
    use super::*;
    use image::codecs::gif::GifEncoder;
    use image::{Delay, Rgba};

    fn picture(side: u32, shade: u8) -> RgbaImage {
        RgbaImage::from_pixel(side, side, Rgba([shade, 0, 0, 255]))
    }

    fn encode(picture: RgbaImage, format: ImageFormat) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        picture.write_to(&mut bytes, format).unwrap();

        bytes.into_inner()
    }

    pub fn gif(count: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = GifEncoder::new(&mut bytes);

        for index in 0..count {
            let delay = Delay::from_numer_denom_ms(50, 1);
            let frame = image::Frame::from_parts(picture(8, index as u8), 0, 0, delay);
            encoder.encode_frame(frame).unwrap();
        }

        drop(encoder);
        bytes
    }

    fn chunk(name: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut bytes = name.to_vec();
        bytes.extend((body.len() as u32).to_le_bytes());
        bytes.extend(body);

        if body.len() % 2 == 1 {
            bytes.push(0);
        }

        bytes
    }

    // The image crate cannot write animated webp, so still ones are packed by hand.
    fn animated_webp(side: u32, delays: &[u32]) -> Vec<u8> {
        let size = (side - 1).to_le_bytes();
        let size = [&size[..3], &size[..3]].concat();

        let has_alpha_and_animation = [0b0001_0010, 0, 0, 0];
        let mut body = b"WEBP".to_vec();
        body.extend(chunk(b"VP8X", &[&has_alpha_and_animation, &size[..]].concat()));
        body.extend(chunk(b"ANIM", &[0; 6]));

        for (index, delay) in delays.iter().enumerate() {
            let still = encode(picture(side, index as u8 * 90), ImageFormat::WebP);
            let position = [0; 6];
            let delay = &delay.to_le_bytes()[..3];

            // everything after the RIFF header of the still file is its pixel chunk
            let frame = [&position, &size[..], delay, &[0], &still[12..]].concat();
            body.extend(chunk(b"ANMF", &frame));
        }

        chunk(b"RIFF", &body)
    }

    fn read_all(file: Vec<u8>) -> Result<Vec<Frame>, String> {
        open(file.into(), Arc::default())?.collect()
    }

    // The red of its first pixel.
    pub fn shade_of(frame: &Frame) -> u8 {
        let Handle::Rgba { pixels, .. } = &frame.handle else {
            panic!("expected decoded pixels");
        };

        pixels[0]
    }

    fn size_of(frame: &Frame) -> (u32, u32) {
        let Handle::Rgba { width, height, .. } = &frame.handle else {
            panic!("expected decoded pixels");
        };

        (*width, *height)
    }

    #[test]
    fn animated_gif_keeps_frames_and_delays() {
        let frames = read_all(gif(3)).unwrap();

        assert_eq!(frames.len(), 3);
        assert_eq!(frames[0].delay, Duration::from_millis(50));
    }

    #[test]
    fn animated_webp_keeps_frames_and_raises_short_delays() {
        let frames = read_all(animated_webp(512, &[100, 5, 60])).unwrap();
        let delays: Vec<u128> = frames.iter().map(|frame| frame.delay.as_millis()).collect();

        assert_eq!(delays, [100, 20, 60]);
        assert_eq!(size_of(&frames[0]), (256, 256));
    }

    #[test]
    fn still_webp_is_one_frame() {
        let bytes = encode(picture(64, 200), ImageFormat::WebP);

        assert_eq!(read_all(bytes).unwrap().len(), 1);
    }

    #[test]
    fn avatar_is_a_small_square() {
        let wide = RgbaImage::from_pixel(640, 200, Rgba([10, 20, 30, 255]));
        let Handle::Rgba { width, height, .. } =
            decode_avatar(&encode(wide, ImageFormat::Png)).unwrap()
        else {
            panic!("expected decoded pixels");
        };

        assert_eq!((width, height), (96, 96));
        assert!(decode_avatar(b"<svg/>").is_err());

        // a gif on a tiny screen whose only frame has 16 million pixels
        assert!(decode_avatar(&huge_frame(4000)).is_err());
    }

    #[test]
    fn photos_fill_the_box_and_never_vanish() {
        assert_eq!(fit_photo((1000, 500)), (330.0, 165.0));
        assert_eq!(fit_photo((10, 10_000)), (100.0, 330.0));
        assert_eq!(fit_photo((0, 0)), (330.0, 330.0));
    }

    #[test]
    fn photo_has_the_pixels_of_the_screen_and_round_corners() {
        let wide = RgbaImage::from_pixel(1000, 500, Rgba([10, 20, 30, 255]));
        let file = encode(wide, ImageFormat::Png);

        for size in [None, Some((1000, 500))] {
            let place = PhotoPlace::Bubble {
                size,
                scale: 2.0,
                is_shaded: true,
                is_round: false,
            };
            let photo = decode_photo(&file, place).unwrap();
            assert_eq!((photo.width, photo.height), (330.0, 165.0));

            // the thumbnail takes the same place, so nothing moves later
            let blurred = decode_thumbnail(&encode(picture(40, 9), ImageFormat::Png), place);
            let blurred = blurred.unwrap();

            if size.is_some() {
                assert_eq!((blurred.width, blurred.height), (330.0, 165.0));
            }

            let Handle::Rgba {
                width,
                height,
                pixels,
                ..
            } = photo.handle
            else {
                panic!("expected decoded pixels");
            };

            assert_eq!((width, height), (660, 330));

            let alpha_at = |x: u32, y: u32| pixels[((y * width + x) * 4 + 3) as usize];
            assert_eq!(alpha_at(0, 0), 0);
            assert_eq!(alpha_at(width - 1, height - 1), 0);
            assert_eq!(alpha_at(12, 0), 255);
            assert_eq!(alpha_at(width / 2, height / 2), 255);

            let blue_at = |y: u32| pixels[((y * width + width / 2) * 4 + 2) as usize];
            assert_eq!(blue_at(height / 2), 30);
            assert!(blue_at(height - 1) < 20);
        }
    }

    #[test]
    fn a_thin_line_does_not_grow_before_it_is_cut() {
        assert_eq!(cut_to_shape((1000, 500), (100, 100)), (500, 500));
        assert_eq!(cut_to_shape((1, 6000), (125, 413)), (1, 3));
        assert_eq!(cut_to_shape((6000, 1), (413, 125)), (3, 1));
        assert_eq!(cut_to_shape((1, 1), (413, 1)), (1, 1));

        let line = DynamicImage::new_rgba8(1, 6000);
        let filled = fill(&line, 125, 413);
        assert_eq!((filled.width(), filled.height()), (125, 413));
    }

    #[test]
    fn oversized_and_broken_files_are_rejected() {
        let wide = RgbaImage::new(LONGEST_SIDE + 1, 1);

        for format in [ImageFormat::WebP, ImageFormat::Png] {
            let error = read_all(encode(wide.clone(), format)).unwrap_err();
            assert!(error.contains("too big"), "{format:?}: {error}");
        }

        assert!(read_all(b"not a picture".to_vec()).is_err());
        assert!(read_all(animated_webp(8, &[100])[..60].to_vec()).is_err());
    }

    #[test]
    fn huge_lossy_picture_in_a_small_webp_is_rejected() {
        let small = [0x9d, 0x01, 0x2a, 8, 0, 8, 0];
        let huge = [0x9d, 0x01, 0x2a, 0xff, 0x3f, 0xff, 0x3f];

        for (size, is_fine) in [(small, true), (huge, false)] {
            let picture = chunk(b"VP8 ", &[&[0x10, 0, 0], &size[..], &[0; 9]].concat());
            let file = [&animated_webp(8, &[100, 100])[..], &picture].concat();

            assert_eq!(read_all(file).is_ok(), is_fine);
        }
    }

    #[test]
    fn shrinking_leaves_no_dark_edge() {
        let mut sticker = RgbaImage::new(512, 512);

        for (x, _, pixel) in sticker.enumerate_pixels_mut() {
            if x > 200 {
                *pixel = Rgba([255, 255, 255, 255]);
            }
        }

        for pixel in shrink(&sticker).pixels() {
            let [red, _, _, alpha] = pixel.0;
            assert!(alpha == 0 || red > 250, "{pixel:?}");
        }
    }
}
