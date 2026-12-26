use std::io::Cursor;
use std::time::Duration;

use iced::widget::image::Handle;
use image::codecs::png::{CompressionType, FilterType, PngDecoder, PngEncoder};
use image::{DynamicImage, ExtendedColorType, ImageEncoder};

use super::{Frame, to_handle};

// for one animation, and only while it is on screen
const LARGEST: usize = 3 * 1024 * 1024;

// the small frames of an animation. unpacking them is much less work than decoding the file
// again with every round, and packed they need little memory
#[derive(Default)]
pub struct Packed {
    frames: Vec<PackedFrame>,
    size: usize,
}

struct PackedFrame {
    png: Vec<u8>,
    delay: Duration,
}

impl Packed {
    // none when it gets too big
    pub fn with(mut self, frame: &Frame) -> Option<Self> {
        let png = pack(&frame.handle)?;
        self.size += png.len();

        if self.size > LARGEST {
            return None;
        }

        self.frames.push(PackedFrame {
            png,
            delay: frame.delay,
        });

        Some(self)
    }

    pub fn frames(&self) -> impl Iterator<Item = Result<Frame, String>> {
        self.frames.iter().map(|frame| {
            Ok(Frame {
                handle: unpack(&frame.png)?,
                delay: frame.delay,
            })
        })
    }
}

fn pack(handle: &Handle) -> Option<Vec<u8>> {
    let Handle::Rgba {
        width,
        height,
        pixels,
        ..
    } = handle
    else {
        return None;
    };

    let mut png = Vec::new();

    PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::Up)
        .write_image(pixels, *width, *height, ExtendedColorType::Rgba8)
        .ok()?;

    png.shrink_to_fit();

    Some(png)
}

fn unpack(png: &[u8]) -> Result<Handle, String> {
    let picture = PngDecoder::new(Cursor::new(png))
        .and_then(DynamicImage::from_decoder)
        .map_err(|error| error.to_string())?;

    Ok(to_handle(picture.into_rgba8()))
}
