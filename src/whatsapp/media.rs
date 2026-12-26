use std::io::{BufRead, Cursor, Seek};
use std::path::PathBuf;

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageDecoder, ImageReader, Rgb, RgbImage};

const LONGEST_SIDE: u32 = 2048;
pub(super) const THUMBNAIL_SIDE: u32 = 72;
const AVATAR_SIDE: u32 = 640;
const JPEG_QUALITY: u8 = 85;

// where a picture comes from that is about to be sent
#[derive(Debug, Clone)]
pub enum PictureSource {
    File(PathBuf),
    // from the clipboard
    Bytes(Vec<u8>),
}

/// A picture ready to upload.
#[derive(Debug)]
pub struct PreparedImage {
    pub jpeg: Vec<u8>,
    pub thumbnail: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Re-encoding also drops hidden data such as the GPS position.
pub fn prepare_image(source: PictureSource) -> Result<PreparedImage, String> {
    let picture = load_upright(source).map_err(|error| error.to_string())?;

    let is_too_big = picture.width().max(picture.height()) > LONGEST_SIDE;
    let picture = if is_too_big {
        picture.resize(
            LONGEST_SIDE,
            LONGEST_SIDE,
            image::imageops::FilterType::Lanczos3,
        )
    } else {
        picture
    };

    let small = picture.thumbnail(THUMBNAIL_SIDE, THUMBNAIL_SIDE);

    Ok(PreparedImage {
        jpeg: encode_jpeg(&picture).map_err(|error| error.to_string())?,
        thumbnail: encode_jpeg(&small).map_err(|error| error.to_string())?,
        width: picture.width(),
        height: picture.height(),
    })
}

// whatsapp wants a square
pub fn prepare_avatar(path: PathBuf) -> Result<Vec<u8>, String> {
    let picture = load_upright(PictureSource::File(path)).map_err(|error| error.to_string())?;
    let square = picture.resize_to_fill(AVATAR_SIDE, AVATAR_SIDE, image::imageops::FilterType::Lanczos3);

    encode_jpeg(&square).map_err(|error| error.to_string())
}

fn load_upright(source: PictureSource) -> image::ImageResult<DynamicImage> {
    match source {
        PictureSource::File(path) => read_upright(ImageReader::open(path)?),
        PictureSource::Bytes(bytes) => read_upright(ImageReader::new(Cursor::new(bytes))),
    }
}

fn read_upright(reader: ImageReader<impl BufRead + Seek>) -> image::ImageResult<DynamicImage> {
    let mut decoder = reader.with_guessed_format()?.into_decoder()?;

    // phones store photos sideways and note the rotation in the file
    let orientation = decoder.orientation()?;
    let mut picture = DynamicImage::from_decoder(decoder)?;
    picture.apply_orientation(orientation);

    Ok(picture)
}

pub(super) fn encode_jpeg(picture: &DynamicImage) -> image::ImageResult<Vec<u8>> {
    let flat = place_on_white(picture);
    let mut jpeg = Cursor::new(Vec::new());

    flat.write_with_encoder(JpegEncoder::new_with_quality(&mut jpeg, JPEG_QUALITY))?;

    Ok(jpeg.into_inner())
}

/// JPEG has no transparency, see-through pixels would turn black.
fn place_on_white(picture: &DynamicImage) -> RgbImage {
    let source = picture.to_rgba8();
    let mut flat = RgbImage::new(source.width(), source.height());

    for (from, to) in source.pixels().zip(flat.pixels_mut()) {
        let [red, green, blue, alpha] = from.0;
        let blend = |color: u8| {
            let visible = u32::from(color) * u32::from(alpha);
            let white = 255 * (255 - u32::from(alpha));

            ((visible + white) / 255) as u8
        };

        *to = Rgb([blend(red), blend(green), blend(blue)]);
    }

    flat
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    #[test]
    fn big_transparent_png_becomes_a_small_white_jpeg() {
        let path = std::env::temp_dir().join("whatsup-rs-test.png");
        RgbaImage::from_pixel(4096, 1024, Rgba([0, 0, 0, 0]))
            .save(&path)
            .unwrap();

        let prepared = prepare_image(PictureSource::File(path)).unwrap();
        assert_eq!((prepared.width, prepared.height), (2048, 512));

        let decoded = image::load_from_memory(&prepared.jpeg).unwrap().to_rgb8();
        assert_eq!(decoded.get_pixel(10, 10).0, [255, 255, 255]);
    }
}
