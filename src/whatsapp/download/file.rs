use whatsapp_rust::download::{DownloadParams, Downloadable};
use whatsapp_rust::prelude::{ProtoMessage, wa};
use wa::message::{ImageMessage, StickerMessage};

use crate::store::Kind;

const LARGEST_PHOTO: u64 = 32 * 1024 * 1024;
const LARGEST_STICKER: u64 = 2 * 1024 * 1024;

// what the message says about its file
pub enum MediaFile {
    Photo(Box<ImageMessage>),
    Sticker(Box<StickerMessage>),
}

impl MediaFile {
    pub fn read(kind: Kind, proto: &[u8]) -> Result<Self, String> {
        let file = match kind {
            Kind::Photo => ImageMessage::decode_from_slice(proto)
                .map(|photo| MediaFile::Photo(Box::new(photo))),
            Kind::Sticker | Kind::LottieSticker => StickerMessage::decode_from_slice(proto)
                .map(|sticker| MediaFile::Sticker(Box::new(sticker))),
            Kind::Text | Kind::Unsupported | Kind::ViewOnce | Kind::Waiting => {
                return Err(String::from("there is nothing to download"));
            }
        };

        file.map_err(|error| error.to_string())
    }

    pub fn reference(&self) -> &dyn Downloadable {
        match self {
            MediaFile::Photo(photo) => &**photo,
            MediaFile::Sticker(sticker) => &**sticker,
        }
    }

    // the same file at the place where the phone put it a second time
    pub fn moved_to(&self, direct_path: String) -> Result<DownloadParams, String> {
        let old = self.reference();

        DownloadParams::reupload(
            direct_path,
            old.media_key().unwrap_or_default(),
            old.file_sha256().unwrap_or_default(),
            old.file_length().unwrap_or_default(),
            old.app_info(),
        )
        .map_err(|error| error.to_string())
    }

    // ours, a name from the sender could be anything
    pub fn extension(&self) -> &'static str {
        match self {
            MediaFile::Photo(photo) => match photo.mimetype.as_deref() {
                Some("image/png") => "png",
                Some("image/webp") => "webp",
                _ => "jpg",
            },
            MediaFile::Sticker(_) => "webp",
        }
    }

    pub fn largest(&self) -> u64 {
        match self {
            MediaFile::Photo(_) => LARGEST_PHOTO,
            MediaFile::Sticker(_) => LARGEST_STICKER,
        }
    }

    // a tiny picture that came with the message
    pub fn into_thumbnail(self) -> Option<Vec<u8>> {
        match self {
            MediaFile::Photo(photo) => photo.jpeg_thumbnail,
            MediaFile::Sticker(sticker) => sticker.png_thumbnail,
        }
    }
}
