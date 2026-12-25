use std::io::Cursor;
use std::time::Duration;

use iced::widget::image::Handle;
use image::codecs::gif::GifDecoder;
use image::codecs::webp::WebPDecoder;
use image::imageops::FilterType;
use image::{
    AnimationDecoder, DynamicImage, Frames, ImageDecoder, ImageFormat, ImageReader, RgbaImage,
};

/// a small file can claim a huge size, so this is checked before decoding
const LONGEST_SIDE: u32 = 2048;
const STICKER_SIDE: u32 = 256;
const AVATAR_SIDE: u32 = 96;

/// must be even, see thin_out
const MOST_FRAMES: usize = 128;
/// a real sticker ends long before this
const MOST_FRAMES_READ: usize = 2048;
const SHORTEST_DELAY: Duration = Duration::from_millis(20);

#[derive(Debug, Clone)]
pub struct Frame {
    pub handle: Handle,
    pub delay: Duration,
}

/// One frame for a still picture, more for an animation.
pub fn decode_sticker(bytes: &[u8]) -> Result<Vec<Frame>, String> {
    let format = image::guess_format(bytes).map_err(|error| error.to_string())?;
    let data = Cursor::new(bytes);

    if format == ImageFormat::Gif {
        let decoder = GifDecoder::new(data).map_err(|error| error.to_string())?;
        check_size(&decoder)?;

        return collect_frames(decoder.into_frames());
    }

    if format == ImageFormat::WebP {
        let decoder = WebPDecoder::new(data).map_err(|error| error.to_string())?;
        check_size(&decoder)?;

        // asking a still webp for its frames panics
        if decoder.has_animation() {
            return collect_frames(decoder.into_frames());
        }
    }

    let picture = decode_still(bytes)?.into_rgba8();

    Ok(vec![to_frame(&picture, Duration::ZERO)])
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
    let decoder = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| error.to_string())?
        .into_decoder()
        .map_err(|error| error.to_string())?;

    check_size(&decoder)?;

    DynamicImage::from_decoder(decoder).map_err(|error| error.to_string())
}

fn check_size(decoder: &impl ImageDecoder) -> Result<(), String> {
    let (width, height) = decoder.dimensions();

    if width.max(height) > LONGEST_SIDE {
        return Err(format!("the picture is too big: {width}x{height}"));
    }

    Ok(())
}

fn collect_frames(source: Frames<'_>) -> Result<Vec<Frame>, String> {
    let mut frames: Vec<Frame> = Vec::new();
    let mut stride = 1;

    for (index, frame) in source.take(MOST_FRAMES_READ).enumerate() {
        let frame = match frame {
            Ok(frame) => frame,
            // a cut off file still shows what came before
            Err(_) if !frames.is_empty() => break,
            Err(error) => return Err(error.to_string()),
        };

        let delay = Duration::from(frame.delay()).max(SHORTEST_DELAY);

        if index % stride != 0 {
            if let Some(last) = frames.last_mut() {
                last.delay += delay;
            }

            continue;
        }

        if frames.len() == MOST_FRAMES {
            frames = thin_out(frames);
            stride *= 2;
        }

        frames.push(to_frame(frame.buffer(), delay));
    }

    if frames.is_empty() {
        return Err("the animation has no frames".into());
    }

    Ok(frames)
}

/// Drops every second frame and shows the ones left for longer.
fn thin_out(frames: Vec<Frame>) -> Vec<Frame> {
    let mut kept: Vec<Frame> = Vec::new();

    for (index, frame) in frames.into_iter().enumerate() {
        if index % 2 == 0 {
            kept.push(frame);
        } else if let Some(last) = kept.last_mut() {
            last.delay += frame.delay;
        }
    }

    kept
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
        delay,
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
mod tests {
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

    fn gif(count: u32) -> Vec<u8> {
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

    fn total_delay(frames: &[Frame]) -> Duration {
        frames.iter().map(|frame| frame.delay).sum()
    }

    fn size_of(frame: &Frame) -> (u32, u32) {
        let Handle::Rgba { width, height, .. } = &frame.handle else {
            panic!("expected decoded pixels");
        };

        (*width, *height)
    }

    #[test]
    fn animated_gif_keeps_frames_and_delays() {
        let frames = decode_sticker(&gif(3)).unwrap();

        assert_eq!(frames.len(), 3);
        assert_eq!(frames[0].delay, Duration::from_millis(50));
    }

    #[test]
    fn animated_webp_keeps_frames_and_raises_short_delays() {
        let frames = decode_sticker(&animated_webp(512, &[100, 5, 60])).unwrap();
        let delays: Vec<u128> = frames.iter().map(|frame| frame.delay.as_millis()).collect();

        assert_eq!(delays, [100, 20, 60]);
        assert_eq!(size_of(&frames[0]), (256, 256));
    }

    #[test]
    fn still_webp_is_one_frame() {
        let bytes = encode(picture(64, 200), ImageFormat::WebP);

        assert_eq!(decode_sticker(&bytes).unwrap().len(), 1);
    }

    #[test]
    fn long_animations_lose_frames_but_not_time() {
        let frames = decode_sticker(&gif(300)).unwrap();

        assert!(frames.len() <= MOST_FRAMES);
        assert_eq!(total_delay(&frames), Duration::from_millis(300 * 50));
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
    }

    #[test]
    fn oversized_and_broken_files_are_rejected() {
        let wide = RgbaImage::new(LONGEST_SIDE + 1, 1);

        for format in [ImageFormat::WebP, ImageFormat::Png, ImageFormat::Gif] {
            let error = decode_sticker(&encode(wide.clone(), format)).unwrap_err();
            assert!(error.contains("too big"), "{format:?}: {error}");
        }

        assert!(decode_sticker(b"not a picture").is_err());
        assert!(decode_sticker(&animated_webp(8, &[100])[..60]).is_err());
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
