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
/// twelve megapixels is what a phone takes
const LONGEST_PHOTO_SIDE: u32 = 6000;

const LARGEST_PHOTO: f32 = 330.0;
const SMALLEST_PHOTO: f32 = 100.0;
/// logical, like the two above
const PHOTO_RADIUS: f32 = 6.0;
/// how far the shade behind the time reaches up, and how dark it is at the edge
const SHADE_HEIGHT: f32 = 40.0;
const SHADE_STRENGTH: f32 = 0.55;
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

/// A small circle from the middle.
pub fn decode_avatar(bytes: &[u8]) -> Result<Handle, String> {
    let picture = decode_still(bytes, LONGEST_SIDE)?;
    let filled = picture.resize_to_fill(AVATAR_SIDE, AVATAR_SIDE, FilterType::Triangle);
    let mut circle = filled.into_rgba8();

    round_corners(&mut circle, AVATAR_SIDE as f32 / 2.0);

    Ok(to_handle(circle))
}

/// As big as the bubble allows, known before the file is here so nothing moves later.
pub fn fit_photo((width, height): (u32, u32)) -> (f32, f32) {
    let width = width.max(1) as f32;
    let height = height.max(1) as f32;
    let scale = (LARGEST_PHOTO / width).min(LARGEST_PHOTO / height);

    (
        (width * scale).max(SMALLEST_PHOTO),
        (height * scale).max(SMALLEST_PHOTO),
    )
}

/// Fills the place the message has for it, and tells how big that is.
/// `scale` is how many pixels of the screen a logical one has. White text at the lower edge
/// can be read when it is `shaded`.
pub fn decode_photo(
    bytes: &[u8],
    size: Option<(u32, u32)>,
    scale: f32,
    shaded: bool,
) -> Result<(Handle, (f32, f32)), String> {
    let picture = decode_still(bytes, LONGEST_PHOTO_SIDE)?;

    // photos from older versions have no size
    let place = fit_photo(size.unwrap_or((picture.width(), picture.height())));
    let width = (place.0 * scale).round().max(1.0) as u32;
    let height = (place.1 * scale).round().max(1.0) as u32;

    let filled = picture.resize_to_fill(width, height, FilterType::Triangle);
    let mut photo = filled.into_rgba8();

    if shaded {
        shade_end(&mut photo, SHADE_HEIGHT * scale);
    }

    round_corners(&mut photo, PHOTO_RADIUS * scale);

    Ok((to_handle(photo), place))
}

fn to_handle(picture: RgbaImage) -> Handle {
    Handle::from_rgba(picture.width(), picture.height(), picture.into_raw())
}

fn shade_end(picture: &mut RgbaImage, reach: f32) {
    let height = picture.height() as f32;

    for (_, y, pixel) in picture.enumerate_pixels_mut() {
        let from_end = height - y as f32 - 0.5;
        let strength = (1.0 - from_end / reach).max(0.0) * SHADE_STRENGTH;

        for color in &mut pixel.0[..3] {
            *color = (f32::from(*color) * (1.0 - strength)).round() as u8;
        }
    }
}

/// The renderer draws pictures with square corners only.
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
            let (handle, place) = decode_photo(&file, size, 2.0, true).unwrap();
            let Handle::Rgba {
                width,
                height,
                pixels,
                ..
            } = handle
            else {
                panic!("expected decoded pixels");
            };

            assert_eq!(place, (330.0, 165.0));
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
