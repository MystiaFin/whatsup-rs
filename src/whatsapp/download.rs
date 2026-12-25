mod expired;
mod file;
mod line;

use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::Mutex;
use whatsapp_rust::Client;
use whatsapp_rust::download::{ClientDownloadError, DownloadLimits, Downloadable};

use crate::paths;
use crate::store::{MediaSource, Store};

use self::expired::{FetchProblem, ask_phone, fetch_or_ask};
use self::file::MediaFile;
use self::line::Line;

// bigger ones wait for a click
const LARGEST_AUTOMATIC: u64 = 10 * 1024 * 1024;

static LINE: Line = Line::new(4);

// downloads of the same file share a lock, so a file is never read half written
static DOWNLOADS: [Mutex<()>; 64] = [const { Mutex::const_new(()) }; 64];

// the file of one message
#[derive(Clone)]
pub struct MediaRequest {
    // none while offline
    pub client: Option<Arc<Client>>,
    pub store: Arc<Store>,
    pub chat: String,
    pub id: String,
    // somebody clicked, so neither its size nor earlier failures matter
    pub is_wanted: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MediaProblem {
    // it can go on with the next connection
    Offline,
    // in bytes
    TooBig(u64),
    Failed(String),
}

impl From<String> for MediaProblem {
    fn from(reason: String) -> Self {
        MediaProblem::Failed(reason)
    }
}

impl MediaRequest {
    pub fn source(&self) -> Result<MediaSource, String> {
        self.store
            .media_source(&self.chat, &self.id)
            .map_err(|error| error.to_string())
    }

    // what can be shown until the file is here
    pub fn thumbnail(&self) -> Option<Vec<u8>> {
        let source = self.source().ok()?;
        let file = MediaFile::read(source.kind, &source.proto?).ok()?;

        file.into_thumbnail()
    }

    // returns where the file is, whatsapp is only asked when it is not here yet
    pub async fn load_file(&self) -> Result<PathBuf, MediaProblem> {
        let account = self.store.account().await;
        let sum: usize = self.id.bytes().map(usize::from).sum();
        let _lock = DOWNLOADS[sum % DOWNLOADS.len()].lock().await;

        let source = self.source()?;

        if let Some(path) = source.path
            && path.exists()
        {
            return Ok(path);
        }

        let Some(proto) = source.proto else {
            return Err(String::from("this message has no download key").into());
        };

        let file = MediaFile::read(source.kind, &proto)?;
        let size = file.reference().file_length().unwrap_or(0);

        if !self.is_wanted && size > LARGEST_AUTOMATIC {
            return Err(MediaProblem::TooBig(size));
        }

        let Some(client) = &self.client else {
            return Err(MediaProblem::Offline);
        };

        let bytes = self.fetch(client, &file, source.sent_at).await?;
        let path = paths::media_file(&self.chat, &self.id, file.extension());
        let _account = self.store.hold_account(account).await?;

        tokio::fs::write(&path, bytes)
            .await
            .map_err(|error| error.to_string())?;

        self.store
            .set_media_path(&self.chat, &self.id, &path)
            .map_err(|error| error.to_string())?;

        Ok(path)
    }

    async fn fetch(
        &self,
        client: &Client,
        file: &MediaFile,
        sent_at: i64,
    ) -> Result<Vec<u8>, String> {
        let largest = file.largest();
        let media_key = file.reference().media_key().unwrap_or_default();

        // the phone can take a minute, others go on in the meantime
        fetch_or_ask(
            download(client, file.reference(), largest, sent_at),
            ask_phone(
                client,
                &self.store,
                &self.chat,
                &self.id,
                media_key,
                self.is_wanted,
            ),
            |new_place| async move {
                let moved = file.moved_to(new_place).map_err(FetchProblem::Other)?;

                download(client, &moved, largest, sent_at).await
            },
        )
        .await
    }
}

async fn download(
    client: &Client,
    file: &dyn Downloadable,
    largest: u64,
    sent_at: i64,
) -> Result<Vec<u8>, FetchProblem> {
    let _turn = LINE.wait(sent_at).await;

    client
        .download(file, DownloadLimits::new(largest, largest))
        .await
        .map_err(|error| match error {
            ClientDownloadError::ReferenceRejected(_) => FetchProblem::Expired,
            other => FetchProblem::Other(other.to_string()),
        })
}
