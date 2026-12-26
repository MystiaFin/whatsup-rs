pub(super) mod describe;

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use image::DynamicImage;
use image::imageops::FilterType;

use super::download::{LARGEST_FILE, Part, read_extension};
use super::media::{PictureSource, PreparedImage, THUMBNAIL_SIDE, encode_jpeg, prepare_image};
use crate::media::movie::{Movie, Step};
use crate::media::mpv;
use crate::media::sound::Sound;
use crate::paths;
use crate::store::{FileFacts, Kind};

const PHOTOS: [&str; 4] = ["jpg", "jpeg", "png", "webp"];
// larger ones are sent as documents, as whatsapp does
const LARGEST_VIDEO: u64 = 100 << 20;
// what whatsapp on a phone plays
const VIDEOS: [&str; 3] = ["mp4", "m4v", "mov"];
const SHOWN_SIDE: u32 = 1200;

static COPIES: AtomicU64 = AtomicU64::new(0);

// ready to be sent
#[derive(Debug)]
pub enum Prepared {
    Photo(PreparedImage),
    File(PreparedFile),
}

// a video, a sound or a document. it can be large, so it stays on the disk
pub struct PreparedFile {
    pub kind: Kind,
    pub name: String,
    pub size: u64,
    pub(super) mimetype: &'static str,
    pub(super) extension: String,
    seconds: Option<u32>,
    pub(super) still: Option<Still>,
    // of our own, the first file can change or go away before it is sent
    pub(super) copy: Part,
}

// the first picture of a video
pub(super) struct Still {
    jpeg: Vec<u8>,
    pub(super) thumbnail: Vec<u8>,
    // of the whole video
    pub(super) size: (u32, u32),
}

impl Prepared {
    // none for a sound and a document
    pub fn picture(&self) -> Option<&[u8]> {
        match self {
            Prepared::Photo(photo) => Some(&photo.jpeg),
            Prepared::File(file) => file.still.as_ref().map(|still| still.jpeg.as_slice()),
        }
    }
}

impl PreparedFile {
    pub fn facts(&self) -> FileFacts {
        FileFacts {
            name: Some(self.name.clone()),
            size: i64::try_from(self.size).ok(),
            seconds: self.seconds,
            ..FileFacts::default()
        }
    }
}

impl std::fmt::Debug for PreparedFile {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("PreparedFile").field("kind", &self.kind).finish_non_exhaustive()
    }
}

pub fn prepare(source: PictureSource) -> Result<Prepared, String> {
    let path = match &source {
        PictureSource::File(path) => path.clone(),
        PictureSource::Bytes(_) => return prepare_image(source).map(Prepared::Photo),
    };

    if PHOTOS.contains(&extension_of(&path).as_str()) {
        return prepare_image(source).map(Prepared::Photo);
    }

    prepare_file(&path).map(Prepared::File)
}

fn prepare_file(path: &Path) -> Result<PreparedFile, String> {
    let about = fs::metadata(path).map_err(|error| error.to_string())?;

    // reading a device or a pipe could go on for ever
    if !about.is_file() {
        return Err(String::from("this is not a file"));
    }

    if about.len() == 0 || about.len() > LARGEST_FILE {
        return Err(format!("the file has {} bytes", about.len()));
    }

    let extension = extension_of(path);
    let copy = copy_file(path, &extension)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();

    let document = PreparedFile {
        kind: Kind::Document,
        name: name.into_owned(),
        size: fs::metadata(&copy.0).map_err(|error| error.to_string())?.len(),
        mimetype: mimetype(&extension),
        extension,
        seconds: None,
        still: None,
        copy,
    };

    Ok(recognize(document))
}

// what cannot be played here would not play on a phone either, it is sent as a document
fn recognize(file: PreparedFile) -> PreparedFile {
    let extension = file.extension.as_str();

    if VIDEOS.contains(&extension) && file.size <= LARGEST_VIDEO {
        match prepare_video(&file.copy.0) {
            Ok(video) => {
                return PreparedFile {
                    kind: Kind::Video,
                    size: video.size,
                    extension: String::from("mp4"),
                    mimetype: mimetype("mp4"),
                    seconds: Some(video.seconds),
                    still: Some(video.still),
                    copy: video.copy,
                    ..file
                };
            }
            Err(error) => log::info!("a video is sent as a document: {error}"),
        }
    }

    if file.mimetype.starts_with("audio/") {
        match Sound::open(&file.copy.0) {
            Ok(sound) => {
                return PreparedFile {
                    kind: Kind::Audio,
                    seconds: sound.seconds.map(|seconds| seconds.round() as u32),
                    ..file
                };
            }
            Err(error) => log::info!("a sound is sent as a document: {error}"),
        }
    }

    file
}

struct Video {
    copy: Part,
    size: u64,
    still: Still,
    seconds: u32,
}

// a phone refuses some videos that can be played here, so none goes out as it is
fn prepare_video(path: &Path) -> Result<Video, String> {
    let expected = Movie::open(path)?.seconds();
    let copy = new_copy("mp4");

    mpv::convert(path, &copy.0)?;

    let (still, seconds) = read_video(&copy.0)?;

    if f64::from(seconds) + 2.0 < expected {
        return Err(format!("only {seconds} of {expected} seconds were converted"));
    }

    Ok(Video {
        size: fs::metadata(&copy.0).map_err(|error| error.to_string())?.len(),
        copy,
        still,
        seconds,
    })
}

fn read_video(path: &Path) -> Result<(Still, u32), String> {
    let mut movie = Movie::open(path)?;
    let (width, height) = movie.size();
    let room = (width.min(SHOWN_SIDE), height.min(SHOWN_SIDE));

    loop {
        let picture = match movie.step(|_| Some(room))? {
            Step::Shown(picture) => DynamicImage::from(picture.pixels),
            Step::Skipped => continue,
            Step::End => return Err(String::from("the video has no pictures")),
        };
        let small = picture.resize(THUMBNAIL_SIDE, THUMBNAIL_SIDE, FilterType::Triangle);
        let still = Still {
            jpeg: encode_jpeg(&picture).map_err(|error| error.to_string())?,
            thumbnail: encode_jpeg(&small).map_err(|error| error.to_string())?,
            size: (width, height),
        };

        return Ok((still, movie.seconds().round() as u32));
    }
}

fn copy_file(path: &Path, extension: &str) -> Result<Part, String> {
    let copy = new_copy(extension);

    fs::copy(path, &copy.0).map_err(|error| error.to_string())?;

    Ok(copy)
}

// nothing is there yet
fn new_copy(extension: &str) -> Part {
    let number = COPIES.fetch_add(1, Ordering::Relaxed);
    let whole = paths::media_file("new", &number.to_string(), extension);

    Part(paths::unfinished(&whole))
}

fn extension_of(path: &Path) -> String {
    read_extension(&path.to_string_lossy())
}

fn mimetype(extension: &str) -> &'static str {
    match extension {
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "ogg" | "opus" => "audio/ogg; codecs=opus",
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        "csv" => "text/csv",
        "zip" => "application/zip",
        "gif" => "image/gif",
        "doc" => "application/msword",
        "xls" => "application/vnd.ms-excel",
        "ppt" => "application/vnd.ms-powerpoint",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::movie::tests::sample;

    fn prepare_sample(name: &str) -> (PreparedFile, Vec<u8>) {
        paths::create_data_dirs().expect("failed to create the folders");

        let file = prepare_file(&sample(name)).expect("failed to prepare");
        let bytes = fs::read(&file.copy.0).expect("failed to read");

        (file, bytes)
    }

    #[test]
    fn a_video_goes_out_the_way_phones_expect_it() {
        let (file, bytes) = prepare_sample("clip.mp4");
        let place = |name: &[u8]| bytes.windows(4).position(|window| window == name);

        assert_eq!(file.kind, Kind::Video);
        assert_eq!(file.size, bytes.len() as u64);
        assert_eq!(file.seconds, Some(2));

        // the profile, what it leaves out, and the level
        let facts = place(b"avcC").expect("it is h264") + 5;
        assert!([66, 77, 100].contains(&bytes[facts]));
        assert!(bytes[facts + 2] <= 42);

        // it can start before all of it is loaded, and kept its sound
        assert!(place(b"moov") < place(b"mdat"));
        assert!(place(b"mp4a").is_some());
    }

    #[test]
    fn a_sideways_video_is_upright_after_that() {
        let (file, _) = prepare_sample("sideways.mp4");

        assert_eq!(file.still.expect("it has a picture").size, (48, 64));
    }
}
