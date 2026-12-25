use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Arc;

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageDecoder, ImageReader, Rgb, RgbImage};
use tokio::sync::Mutex;
use whatsapp_rust::Client;
use whatsapp_rust::download::{DownloadLimits, Downloadable};
use whatsapp_rust::prelude::{ProtoMessage, wa};

use crate::paths;
use crate::store::{Kind, Store};

const LARGEST_PHOTO: u64 = 32 * 1024 * 1024;
const LARGEST_STICKER: u64 = 2 * 1024 * 1024;
const LONGEST_SIDE: u32 = 2048;
const THUMBNAIL_SIDE: u32 = 72;
const JPEG_QUALITY: u8 = 85;

/// Downloads of the same file share a lock, so a file is never read half written.
static DOWNLOADS: [Mutex<()>; 8] = [const { Mutex::const_new(()) }; 8];

/// Returns where the file is, without asking WhatsApp when it is already here.
pub async fn download_media(
    client: Arc<Client>,
    store: Arc<Store>,
    chat: String,
    id: String,
) -> Result<PathBuf, String> {
    let account = store.account().await;
    let sum: usize = id.bytes().map(usize::from).sum();
    let _lock = DOWNLOADS[sum % DOWNLOADS.len()].lock().await;

    let source = store
        .media_source(&chat, &id)
        .map_err(|error| error.to_string())?;

    if let Some(path) = source.path
        && path.exists()
    {
        return Ok(path);
    }

    let proto = source.proto.ok_or("this message has no download key")?;

    // the extension is ours, a name from the sender could be anything
    let (bytes, extension) = match source.kind {
        Kind::Photo => {
            let photo = wa::message::ImageMessage::decode_from_slice(&proto)
                .map_err(|error| error.to_string())?;
            let extension = match photo.mimetype.as_deref() {
                Some("image/png") => "png",
                Some("image/webp") => "webp",
                _ => "jpg",
            };

            (download(&client, &photo, LARGEST_PHOTO).await?, extension)
        }
        Kind::Sticker => {
            let sticker = wa::message::StickerMessage::decode_from_slice(&proto)
                .map_err(|error| error.to_string())?;

            (download(&client, &sticker, LARGEST_STICKER).await?, "webp")
        }
        Kind::Text
        | Kind::LottieSticker
        | Kind::Unsupported
        | Kind::ViewOnce
        | Kind::Waiting => return Err("there is nothing to download".into()),
    };

    let path = paths::media_file(&chat, &id, extension);
    let _account = store.hold_account(account).await?;

    tokio::fs::write(&path, bytes)
        .await
        .map_err(|error| error.to_string())?;

    store
        .set_media_path(&chat, &id, &path)
        .map_err(|error| error.to_string())?;

    Ok(path)
}

async fn download(
    client: &Client,
    file: &dyn Downloadable,
    largest: u64,
) -> Result<Vec<u8>, String> {
    client
        .download(file, DownloadLimits::new(largest, largest))
        .await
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
