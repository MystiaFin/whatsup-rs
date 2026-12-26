mod expired;
mod file;
mod line;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokio::sync::Mutex;
use whatsapp_rust::Client;
use whatsapp_rust::download::{ClientDownloadError, DownloadLimits, Downloadable};

use crate::paths;
use crate::store::{MediaSource, Store};

use self::expired::{FetchProblem, ask_phone, fetch_or_ask};
use self::file::MediaFile;
pub(super) use self::file::{LARGEST_FILE, read_extension};
use self::line::Line;

// bigger ones wait for a click
const LARGEST_AUTOMATIC: u64 = 10 * 1024 * 1024;

static LINE: Line = Line::new(4);

// downloads of the same file share a lock, so a file is never read half written
static DOWNLOADS: [Mutex<()>; 64] = [const { Mutex::const_new(()) }; 64];

// a file that is not complete yet, it goes away unless it gets its real name
pub(super) struct Part(pub(super) PathBuf);

impl Drop for Part {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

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
        self.described()?.into_thumbnail()
    }

    // a picture that came with the message as a whole
    pub fn inside(&self) -> Option<Vec<u8>> {
        self.described()?.into_whole()
    }

    fn described(&self) -> Option<MediaFile> {
        let source = self.source().ok()?;

        MediaFile::read(source.kind, &source.proto?).ok()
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

        let path = paths::media_file(&self.chat, &self.id, &file.extension());
        let part = Part(paths::unfinished(&path));

        self.fetch(client, &file, &part.0, source.sent_at).await?;

        let _account = self.store.hold_account(account).await?;

        tokio::fs::rename(&part.0, &path)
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
        to: &Path,
        sent_at: i64,
    ) -> Result<(), String> {
        // the size in the message is only what the sender says
        let largest = if self.is_wanted {
            file.largest()
        } else {
            u64::min(file.largest(), LARGEST_AUTOMATIC)
        };
        let media_key = file.reference().media_key().unwrap_or_default();

        // the phone only has the files of messages
        if matches!(file, MediaFile::Link(_)) {
            return download(client, file.reference(), to, largest, sent_at)
                .await
                .map_err(|problem| match problem {
                    FetchProblem::Expired => String::from("the picture of a link expired"),
                    FetchProblem::Other(problem) => problem,
                });
        }

        // the phone can take a minute, others go on in the meantime
        fetch_or_ask(
            download(client, file.reference(), to, largest, sent_at),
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

                download(client, &moved, to, largest, sent_at).await
            },
        )
        .await
    }
}

async fn download(
    client: &Client,
    file: &dyn Downloadable,
    to: &Path,
    largest: u64,
    sent_at: i64,
) -> Result<(), FetchProblem> {
    let _turn = LINE.wait(sent_at).await;
    let part = std::fs::File::create(to).map_err(|error| FetchProblem::Other(error.to_string()))?;

    client
        .download_to_writer(file, part, DownloadLimits::new(largest, largest))
        .await
        .map(|_part| ())
        .map_err(|error| match error {
            ClientDownloadError::ReferenceRejected(_) => FetchProblem::Expired,
            other => FetchProblem::Other(other.to_string()),
        })
}
