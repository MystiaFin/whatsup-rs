use whatsapp_rust::download::{DownloadParams, Downloadable, MediaType};
use whatsapp_rust::prelude::{ProtoMessage, wa};
use wa::message::{AudioMessage, DocumentMessage, ExtendedTextMessage, ImageMessage, StickerMessage, VideoMessage};

use super::super::content::has_large_picture;
use crate::store::Kind;

const LARGEST_PHOTO: u64 = 32 * 1024 * 1024;
// what whatsapp allows for everything else
pub(in crate::whatsapp) const LARGEST_FILE: u64 = 2 * 1024 * 1024 * 1024;
const LONGEST_EXTENSION: usize = 10;
const LARGEST_STICKER: u64 = 2 * 1024 * 1024;

// the picture of the page behind a link
pub struct LinkPicture(ExtendedTextMessage);

impl Downloadable for LinkPicture {
    fn direct_path(&self) -> Option<&str> {
        self.0.thumbnail_direct_path.as_deref()
    }

    fn media_key(&self) -> Option<&[u8]> {
        self.0.media_key.as_deref()
    }

    fn file_enc_sha256(&self) -> Option<&[u8]> {
        self.0.thumbnail_enc_sha256.as_deref()
    }

    fn file_sha256(&self) -> Option<&[u8]> {
        self.0.thumbnail_sha256.as_deref()
    }

    // the message does not say it
    fn file_length(&self) -> Option<u64> {
        None
    }

    fn app_info(&self) -> MediaType {
        MediaType::LinkThumbnail
    }
}

// what the message says about its file
pub enum MediaFile {
    Photo(Box<ImageMessage>),
    Sticker(Box<StickerMessage>),
    Video(Box<VideoMessage>),
    Audio(Box<AudioMessage>),
    Document(Box<DocumentMessage>),
    Link(Box<LinkPicture>),
}

impl MediaFile {
    pub fn read(kind: Kind, proto: &[u8]) -> Result<Self, String> {
        let file = match kind {
            Kind::Photo => ImageMessage::decode_from_slice(proto)
                .map(|photo| MediaFile::Photo(Box::new(photo))),
            Kind::Sticker | Kind::LottieSticker => StickerMessage::decode_from_slice(proto)
                .map(|sticker| MediaFile::Sticker(Box::new(sticker))),
            Kind::Video | Kind::Gif | Kind::VideoNote => VideoMessage::decode_from_slice(proto)
                .map(|video| MediaFile::Video(Box::new(video))),
            Kind::Voice | Kind::Audio => AudioMessage::decode_from_slice(proto)
                .map(|audio| MediaFile::Audio(Box::new(audio))),
            Kind::Document => DocumentMessage::decode_from_slice(proto)
                .map(|document| MediaFile::Document(Box::new(document))),
            Kind::Text => ExtendedTextMessage::decode_from_slice(proto)
                .map(|link| MediaFile::Link(Box::new(LinkPicture(link)))),
            Kind::Unsupported | Kind::ViewOnce | Kind::Waiting | Kind::Call => {
                return Err(String::from("there is nothing to download"));
            }
        };

        file.map_err(|error| error.to_string())
    }

    pub fn reference(&self) -> &dyn Downloadable {
        match self {
            MediaFile::Photo(photo) => &**photo,
            MediaFile::Sticker(sticker) => &**sticker,
            MediaFile::Video(video) => &**video,
            MediaFile::Audio(audio) => &**audio,
            MediaFile::Document(document) => &**document,
            MediaFile::Link(link) => &**link,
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

    // short, and only letters and digits
    pub fn extension(&self) -> String {
        let extension = match self {
            MediaFile::Photo(photo) => match photo.mimetype.as_deref() {
                Some("image/png") => "png",
                Some("image/webp") => "webp",
                _ => "jpg",
            },
            MediaFile::Sticker(_) => "webp",
            MediaFile::Link(_) => "jpg",
            MediaFile::Video(video) => match video.mimetype.as_deref() {
                Some("video/3gpp") => "3gp",
                Some("video/quicktime") => "mov",
                _ => "mp4",
            },
            // a voice message also says which codec it has
            MediaFile::Audio(audio) => match audio.mimetype.as_deref() {
                Some("audio/mp4" | "audio/x-m4a") => "m4a",
                Some("audio/mpeg") => "mp3",
                Some("audio/aac") => "aac",
                Some("audio/amr") => "amr",
                Some("audio/wav" | "audio/x-wav") => "wav",
                _ => "ogg",
            },
            MediaFile::Document(document) => {
                return read_extension(document.file_name.as_deref().unwrap_or_default());
            }
        };

        String::from(extension)
    }

    pub fn largest(&self) -> u64 {
        match self {
            MediaFile::Photo(_) => LARGEST_PHOTO,
            MediaFile::Sticker(_) | MediaFile::Link(_) => LARGEST_STICKER,
            MediaFile::Video(_) | MediaFile::Audio(_) | MediaFile::Document(_) => LARGEST_FILE,
        }
    }

    // the small picture of a link when there is no larger one
    pub fn into_whole(self) -> Option<Vec<u8>> {
        match self {
            MediaFile::Link(link) if !has_large_picture(&link.0) => link.0.jpeg_thumbnail,
            _ => None,
        }
    }

    // a tiny picture that came with the message
    pub fn into_thumbnail(self) -> Option<Vec<u8>> {
        match self {
            MediaFile::Photo(photo) => photo.jpeg_thumbnail,
            MediaFile::Sticker(sticker) => sticker.png_thumbnail,
            MediaFile::Video(video) => video.jpeg_thumbnail,
            MediaFile::Link(link) => link.0.jpeg_thumbnail,
            MediaFile::Audio(_) | MediaFile::Document(_) => None,
        }
    }
}

// the name comes from the sender and could be anything
pub(in crate::whatsapp) fn read_extension(name: &str) -> String {
    let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
    let is_usual = extension.chars().all(|letter| letter.is_ascii_alphanumeric());

    if extension.is_empty() || !is_usual || extension.len() > LONGEST_EXTENSION {
        return String::from("bin");
    }

    extension.to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_harmless_extension_is_kept() {
        assert_eq!(read_extension("Plan.PDF"), "pdf");
        assert_eq!(read_extension("a.tar.gz"), "gz");
        assert_eq!(read_extension("no name"), "bin");
        assert_eq!(read_extension("a.b/../../c"), "bin");
        assert_eq!(read_extension("a."), "bin");
    }
}
