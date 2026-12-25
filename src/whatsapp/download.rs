use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::Mutex;
use whatsapp_rust::Client;
use whatsapp_rust::download::{DownloadLimits, Downloadable};
use whatsapp_rust::prelude::{ProtoMessage, wa};

use crate::paths;
use crate::store::{Kind, Store};

const LARGEST_PHOTO: u64 = 32 * 1024 * 1024;
const LARGEST_STICKER: u64 = 2 * 1024 * 1024;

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
