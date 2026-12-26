use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use whatsapp_rust::Client;
use whatsapp_rust::prelude::wa;
use whatsapp_rust::upload::UploadResponse;
use whatsapp_rust::wacore::download::MediaType;
use whatsapp_rust::wacore::upload::{
    EncryptedMediaInfo, UploadSource, encrypt_media_streaming,
};

use super::Failure;
use crate::paths;
use crate::whatsapp::download::Part;

// says in the message where the file is
macro_rules! fill_in {
    ($file:expr, $upload:expr) => {{
        let upload = $upload;

        $file.url = Some(upload.url);
        $file.direct_path = Some(upload.direct_path);
        $file.media_key = Some(upload.media_key.to_vec());
        $file.media_key_timestamp = Some(upload.media_key_timestamp);
        $file.file_sha256 = Some(upload.file_sha256.to_vec());
        $file.file_enc_sha256 = Some(upload.file_enc_sha256.to_vec());
        $file.file_length = Some(upload.file_length);
    }};
}

// a forwarded file is already there, and most messages have none
pub async fn upload_file(
    client: &Client,
    path: Option<&str>,
    message: &mut wa::Message,
) -> Result<(), Failure> {
    let message = without_wrapper(message);

    if let Some(image) = message.image_message.as_option_mut()
        && image.media_key.is_none()
    {
        fill_in!(image, upload(client, path, MediaType::Image).await?);
    } else if let Some(video) = message.video_message.as_option_mut()
        && video.media_key.is_none()
    {
        let upload = upload(client, path, MediaType::Video).await?;

        video.streaming_sidecar = upload.streaming_sidecar.clone();
        fill_in!(video, upload);
    } else if let Some(audio) = message.audio_message.as_option_mut()
        && audio.media_key.is_none()
    {
        let upload = upload(client, path, MediaType::Audio).await?;

        audio.streaming_sidecar = upload.streaming_sidecar.clone();
        fill_in!(audio, upload);
    } else if let Some(document) = message.document_message.as_option_mut()
        && document.media_key.is_none()
    {
        fill_in!(document, upload(client, path, MediaType::Document).await?);
    }

    Ok(())
}

// a document with words lies in another message
fn without_wrapper(message: &mut wa::Message) -> &mut wa::Message {
    let is_wrapped = message
        .document_with_caption_message
        .as_option()
        .is_some_and(|wrapper| wrapper.message.is_set());

    if !is_wrapped {
        return message;
    }

    message
        .document_with_caption_message
        .get_or_insert_default()
        .message
        .get_or_insert_default()
}

// piece by piece from the disk, a file can be larger than the memory
async fn upload(
    client: &Client,
    path: Option<&str>,
    kind: MediaType,
) -> Result<UploadResponse, Failure> {
    let path = PathBuf::from(path.ok_or("the file is gone")?);
    let encrypted = Part(paths::unfinished(&path));

    let target = encrypted.0.clone();
    let encrypt = move || encrypt(&path, &target, kind);
    let (length, keys) = tokio::task::spawn_blocking(encrypt)
        .await
        .map_err(|error| Failure::Passing(error.to_string()))??;

    let source = EncryptedFile {
        file: encrypted,
        length,
    };

    client
        .upload_stream(source, keys, kind)
        .await
        .map_err(|error| Failure::Passing(error.to_string()))
}

fn encrypt(
    path: &Path,
    target: &Path,
    kind: MediaType,
) -> Result<(u64, EncryptedMediaInfo), Failure> {
    let source = BufReader::new(File::open(path)?);
    let mut encrypted = BufWriter::new(File::create(target)?);
    let keys = encrypt_media_streaming(source, &mut encrypted, kind)
        .map_err(|error| Failure::Passing(error.to_string()))?;

    encrypted.flush()?;

    Ok((std::fs::metadata(target)?.len(), keys))
}

struct EncryptedFile {
    file: Part,
    length: u64,
}

impl UploadSource for EncryptedFile {
    fn len(&self) -> u64 {
        self.length
    }

    fn reader_from(&self, offset: u64) -> std::io::Result<Box<dyn Read + Send>> {
        let mut file = File::open(&self.file.0)?;
        file.seek(SeekFrom::Start(offset))?;

        Ok(Box::new(file))
    }
}
