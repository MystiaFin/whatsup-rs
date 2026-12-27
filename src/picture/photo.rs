use iced::widget::image::Handle;
use iced::Size;
use image::imageops::{FilterType, crop_imm};
use image::{DynamicImage, RgbaImage};

use super::{decode_still, fill, round_corners, to_handle};

// twelve megapixels is what a phone takes
const LONGEST_PHOTO_SIDE: u32 = 6000;
// enough to look closer, three of them are in memory
const LONGEST_VIEWED_SIDE: u32 = 2560;
// it comes from the sender and should have about a hundred
const LONGEST_THUMBNAIL_SIDE: u32 = 512;
// in pixels of the thumbnail, hides its blocks
const THUMBNAIL_BLUR: f32 = 1.5;

pub const LARGEST_PHOTO: f32 = 330.0;
const SMALLEST_PHOTO: f32 = 100.0;
// logical, like the two above
const PHOTO_RADIUS: f32 = 6.0;
// how far the shade behind the time reaches up, and how dark it is at the edge
const SHADE_HEIGHT: f32 = 40.0;
const SHADE_STRENGTH: f32 = 0.55;

// As big as the bubble allows, known before the file is here so nothing moves later.
pub fn fit_photo((width, height): (u32, u32)) -> (f32, f32) {
    let width = width.max(1) as f32;
    let height = height.max(1) as f32;
    let scale = (LARGEST_PHOTO / width).min(LARGEST_PHOTO / height);

    (
        (width * scale).max(SMALLEST_PHOTO),
        (height * scale).max(SMALLEST_PHOTO),
    )
}

// what a photo is decoded for
#[derive(Debug, Clone, Copy)]
pub enum PhotoPlace {
    Bubble {
        // as the message says, none in those from older versions
        size: Option<(u32, u32)>,
        // pixels of the screen per logical one
        scale: f32,
        // white text at the lower edge can be read
        is_shaded: bool,
        // a video recorded inside the chat
        is_round: bool,
    },
    // all of it, the renderer makes it fit
    Viewer,
}

// ready to be drawn. the size is logical
#[derive(Debug, Clone)]
pub struct ShownPhoto {
    pub handle: Handle,
    pub width: f32,
    pub height: f32,
}

// in a bubble it has the pixels it needs on screen and round corners, the renderer can do
// neither well
pub fn decode_photo(file: &[u8], place: PhotoPlace) -> Result<ShownPhoto, String> {
    let picture = decode_still(file, LONGEST_PHOTO_SIDE)?;

    Ok(fill_place(picture, place))
}

// stands in until the photo is here
pub fn decode_thumbnail(thumbnail: &[u8], place: PhotoPlace) -> Result<ShownPhoto, String> {
    let picture = blur_thumbnail(thumbnail)?;

    Ok(fill_place(picture, place))
}

fn blur_thumbnail(thumbnail: &[u8]) -> Result<DynamicImage, String> {
    let picture = decode_still(thumbnail, LONGEST_THUMBNAIL_SIDE)?;

    Ok(picture.fast_blur(THUMBNAIL_BLUR))
}

pub fn fill_place(picture: DynamicImage, place: PhotoPlace) -> ShownPhoto {
    let own_size = (picture.width(), picture.height());

    let PhotoPlace::Bubble {
        size,
        scale,
        is_shaded,
        is_round,
    } = place
    else {
        let is_too_big = own_size.0.max(own_size.1) > LONGEST_VIEWED_SIDE;

        let viewed = if is_too_big {
            picture.resize(LONGEST_VIEWED_SIDE, LONGEST_VIEWED_SIDE, FilterType::Triangle)
        } else {
            picture
        };

        return ShownPhoto {
            handle: to_handle(viewed.into_rgba8()),
            width: own_size.0 as f32,
            height: own_size.1 as f32,
        };
    };

    let (width, height) = fit_photo(size.unwrap_or(own_size));
    let pixel_width = (width * scale).round().max(1.0) as u32;
    let pixel_height = (height * scale).round().max(1.0) as u32;

    let mut photo = fill(&picture, pixel_width, pixel_height).into_rgba8();

    if is_shaded {
        shade_end(&mut photo, SHADE_HEIGHT * scale);
    }

    let radius = if is_round {
        pixel_width.min(pixel_height) as f32 / 2.0
    } else {
        PHOTO_RADIUS * scale
    };

    round_corners(&mut photo, radius);

    ShownPhoto {
        handle: to_handle(photo),
        width,
        height,
    }
}

// for the strip below the viewer
pub fn decode_square(file: &[u8], side: u32) -> Result<Handle, String> {
    let picture = decode_still(file, LONGEST_PHOTO_SIDE)?;
    let side = side.max(1);

    Ok(to_handle(fill(&picture, side, side).into_rgba8()))
}

// one of many next to each other. the size is in pixels of the screen
pub fn decode_tile(file: &[u8], width: u32, height: u32, radius: f32) -> Result<Handle, String> {
    let picture = decode_still(file, LONGEST_PHOTO_SIDE)?;
    let mut tile = fill(&picture, width.max(1), height.max(1)).into_rgba8();

    round_corners(&mut tile, radius);

    Ok(to_handle(tile))
}

// for the right end of a box, only its corners on that side are round. the size is logical
pub fn decode_quoted(file: &[u8], size: Size, radius: f32, scale: f32) -> Result<Handle, String> {
    let picture = decode_still(file, LONGEST_PHOTO_SIDE)?;
    let pixels = |length: f32| (length * scale).round().max(1.0) as u32;
    let (width, height, left) = (pixels(size.width), pixels(size.height), pixels(radius));

    // the round corners on the left are cut away again
    let mut tile = fill(&picture, width + left, height).into_rgba8();
    round_corners(&mut tile, radius * scale);

    Ok(to_handle(crop_imm(&tile, left, 0, width, height).to_image()))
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
