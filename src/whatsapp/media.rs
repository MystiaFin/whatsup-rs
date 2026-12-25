use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Arc;

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageDecoder, ImageReader, Rgb, RgbImage};
use whatsapp_rust::Client;
use whatsapp_rust::download::DownloadLimits;
use whatsapp_rust::prelude::{ProtoMessage, wa};

use crate::paths;
use crate::store::Store;

const LARGEST_DOWNLOAD: u64 = 32 * 1024 * 1024;
const LONGEST_SIDE: u32 = 2048;
const THUMBNAIL_SIDE: u32 = 72;
const JPEG_QUALITY: u8 = 85;

pub async fn download_image(
    client: Arc<Client>,
    store: Arc<Store>,
    chat: String,
    id: String,
) -> Result<(), String> {
    let (_, proto) = store
        .media_proto(&chat, &id)
        .map_err(|error| error.to_string())?;
    let proto = proto.ok_or("this image has no download key")?;

    let image =
        wa::message::ImageMessage::decode_from_slice(&proto).map_err(|error| error.to_string())?;

    let limits = DownloadLimits::new(LARGEST_DOWNLOAD, LARGEST_DOWNLOAD);
    let bytes = client
        .download(&image, limits)
        .await
        .map_err(|error| error.to_string())?;

    let extension = match image.mimetype.as_deref() {
        Some("image/png") => "png",
        Some("image/webp") => "webp",
        _ => "jpg",
    };

    let path = paths::media_file(&chat, &id, extension);

    tokio::fs::write(&path, bytes)
        .await
        .map_err(|error| error.to_string())?;

    store
        .set_media_path(&chat, &id, &path)
        .map_err(|error| error.to_string())
}

/// A picture ready to upload.
pub struct PreparedImage {
    pub jpeg: Vec<u8>,
    pub thumbnail: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Re-encoding also drops hidden data such as the GPS position.
pub fn prepare_image(path: PathBuf) -> Result<PreparedImage, String> {
    let picture = load_upright(path).map_err(|error| error.to_string())?;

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

fn load_upright(path: PathBuf) -> image::ImageResult<DynamicImage> {
    let mut decoder = ImageReader::open(path)?
        .with_guessed_format()?
        .into_decoder()?;

    // phones store photos sideways and note the rotation in the file
    let orientation = decoder.orientation()?;
    let mut picture = DynamicImage::from_decoder(decoder)?;
    picture.apply_orientation(orientation);

    Ok(picture)
}

fn encode_jpeg(picture: &DynamicImage) -> image::ImageResult<Vec<u8>> {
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
        let path = std::env::temp_dir().join("wa-iced-test.png");
        RgbaImage::from_pixel(4096, 1024, Rgba([0, 0, 0, 0]))
            .save(&path)
            .unwrap();

        let prepared = prepare_image(path).unwrap();
        assert_eq!((prepared.width, prepared.height), (2048, 512));

        let decoded = image::load_from_memory(&prepared.jpeg).unwrap().to_rgb8();
        assert_eq!(decoded.get_pixel(10, 10).0, [255, 255, 255]);
    }
}
