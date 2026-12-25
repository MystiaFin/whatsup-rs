mod gif;
mod player;
mod source;

pub use player::Player;

use std::io::{BufReader, Cursor};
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

/// Webp and still pictures cannot be read in pieces, they need all of their size in memory.
/// A small file can claim a huge one, so this is checked before decoding.
const LONGEST_SIDE: u32 = 2048;
/// the picture, one frame on it and the result at the same time
const MOST_MEMORY: u64 = 3 * 4 * (LONGEST_SIDE as u64).pow(2);
const STICKER_SIDE: u32 = 256;
const AVATAR_SIDE: u32 = 96;

const SHORTEST_DELAY: Duration = Duration::from_millis(20);

#[derive(Debug, Clone)]
pub struct Frame {
    pub handle: Handle,
    pub delay: Duration,
}

/// Each one is decoded when it is asked for.
type Frames = Box<dyn Iterator<Item = Result<Frame, String>>>;

/// The picture itself, or the start of an animation.
pub fn decode_first(file: Vec<u8>) -> Result<Frame, String> {
    let mut frames = open(file.into(), Arc::default())?;

    frames.next().ok_or("the picture is empty")?
}

/// One frame for a still picture, more for an animation. The flag ends it early.
fn open(file: Arc<[u8]>, stop: Arc<AtomicBool>) -> Result<Frames, String> {
    let format = image::guess_format(&file).map_err(|error| error.to_string())?;
    let source = Source::new(file.clone(), stop);

    if format == ImageFormat::Gif {
        return Ok(Box::new(GifFrames::new(source)?));
    }

    if format == ImageFormat::WebP {
        let decoder =
            WebPDecoder::new(BufReader::new(source)).map_err(|error| error.to_string())?;
        check_size(&decoder, &file)?;

        // asking a still webp for its frames panics
        if decoder.has_animation() {
            let frames = decoder.into_frames().map(|frame| {
                let frame = frame.map_err(|error| error.to_string())?;

                Ok(to_frame(frame.buffer(), frame.delay().into()))
            });

            return Ok(Box::new(frames));
        }
    }

    let picture = decode_still(&file)?.into_rgba8();
    let frame = to_frame(&picture, Duration::ZERO);

    Ok(Box::new(std::iter::once(Ok(frame))))
}

/// A small square from the middle, the view rounds it.
pub fn decode_avatar(bytes: &[u8]) -> Result<Handle, String> {
    let picture = decode_still(bytes)?;
    let filled = picture.resize_to_fill(AVATAR_SIDE, AVATAR_SIDE, FilterType::Triangle);

    Ok(Handle::from_rgba(
        AVATAR_SIDE,
        AVATAR_SIDE,
        filled.into_rgba8().into_raw(),
    ))
}

fn decode_still(bytes: &[u8]) -> Result<DynamicImage, String> {
    let mut limits = Limits::no_limits();
    limits.max_alloc = Some(MOST_MEMORY);

    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| error.to_string())?;
    reader.limits(limits);

    let decoder = reader.into_decoder().map_err(|error| error.to_string())?;
    check_size(&decoder, bytes)?;

    DynamicImage::from_decoder(decoder).map_err(|error| error.to_string())
}

fn check_size(decoder: &impl ImageDecoder, bytes: &[u8]) -> Result<(), String> {
    let (width, height) = decoder.dimensions();

    if width.max(height) > LONGEST_SIDE {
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
        handle: Handle::from_rgba(small.width(), small.height(), small.into_raw()),
        delay: delay.max(SHORTEST_DELAY),
    }
}

fn shrink(picture: &RgbaImage) -> RgbaImage {
    let longest = picture.width().max(picture.height());
    let width = (picture.width() * STICKER_SIDE / longest).max(1);
    let height = (picture.height() * STICKER_SIDE / longest).max(1);

    // see-through pixels are often black, unweighted they leave a dark edge
    let mut weighted = picture.clone();

    for pixel in weighted.pixels_mut() {
        let [red, green, blue, alpha] = pixel.0;
        let weigh = |color: u8| (u16::from(color) * u16::from(alpha) / 255) as u8;

        pixel.0 = [weigh(red), weigh(green), weigh(blue), alpha];
    }

    let mut small = image::imageops::thumbnail(&weighted, width, height);

    for pixel in small.pixels_mut() {
        let [red, green, blue, alpha] = pixel.0;

        if alpha == 0 {
            continue;
        }

        let restore = |color: u8| (u16::from(color) * 255 / u16::from(alpha)).min(255) as u8;

        pixel.0 = [restore(red), restore(green), restore(blue), alpha];
    }

    small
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

    /// The image crate cannot write animated webp, so still ones are packed by hand.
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

    /// The red of its first pixel.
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
