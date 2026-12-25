use iced::widget::image::Handle;
use image::RgbaImage;
use image::imageops::FilterType;

use super::{decode_still, round_corners, to_handle};

/// twelve megapixels is what a phone takes
const LONGEST_PHOTO_SIDE: u32 = 6000;

const LARGEST_PHOTO: f32 = 330.0;
const SMALLEST_PHOTO: f32 = 100.0;
/// logical, like the two above
const PHOTO_RADIUS: f32 = 6.0;
/// how far the shade behind the time reaches up, and how dark it is at the edge
const SHADE_HEIGHT: f32 = 40.0;
const SHADE_STRENGTH: f32 = 0.55;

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
