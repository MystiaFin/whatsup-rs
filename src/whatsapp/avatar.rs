use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use iced::widget::image::Handle;
use tokio::sync::{Mutex, Semaphore};
use tokio::time::Instant;
use whatsapp_rust::http::HttpRequest;
use whatsapp_rust::prelude::Jid;
use whatsapp_rust::wacore_binary::JidExt;
use whatsapp_rust::{
    Client, ContactError, ErrorChainExt, ProfilePictureLookup, ProfilePictureRequest,
    ProfilePictureTarget, ProfilePictureType,
};

use crate::store::{SavedAvatar, Store};
use crate::{paths, picture};

const LARGEST_FILE: u64 = 2 * 1024 * 1024;
const DAY: i64 = 24 * 60 * 60;
const DOWNLOAD_LIMIT: Duration = Duration::from_secs(30);

// a burst of lookups is what whatsapp slows down or bans for
static LOOKUPS: Semaphore = Semaphore::const_new(2);
const PAUSE_BETWEEN: Duration = Duration::from_millis(200);

static BLOCKED_UNTIL: Mutex<Option<Instant>> = Mutex::const_new(None);
const DEFAULT_BLOCK: Duration = Duration::from_secs(15 * 60);
const TOO_MANY_REQUESTS: u16 = 429;

// What is stored on this computer.
#[derive(Debug, Clone)]
pub struct CachedAvatar {
    pub picture: Option<Handle>,
    // false when whatsapp should be asked again
    pub is_fresh: bool,
}

#[derive(Debug, Clone)]
pub enum FetchedAvatar {
    New(Handle),
    Unchanged,
    // there is none or it is hidden from me
    Missing,
}

pub async fn load_avatar(store: Arc<Store>, id: String) -> CachedAvatar {
    let load = move || {
        let nothing = CachedAvatar {
            picture: None,
            is_fresh: false,
        };

        let Ok(Some(saved)) = store.avatar(&id) else {
            return nothing;
        };

        let age = chrono::Utc::now().timestamp() - saved.checked_at;
        let is_recent = (0..DAY).contains(&age);

        let Some(path) = saved.path else {
            return CachedAvatar {
                picture: None,
                is_fresh: is_recent,
            };
        };

        let bytes = std::fs::read(&path).map_err(|error| error.to_string());

        match bytes.and_then(|bytes| picture::decode_avatar(&bytes)) {
            Ok(picture) => CachedAvatar {
                picture: Some(picture),
                is_fresh: is_recent,
            },
            Err(error) => {
                log::warn!("failed to read a profile picture: {error}");

                // while the file exists whatsapp is told that nothing is missing
                let _ = std::fs::remove_file(&path);

                nothing
            }
        }
    };

    tokio::task::spawn_blocking(load)
        .await
        .unwrap_or(CachedAvatar {
            picture: None,
            is_fresh: false,
        })
}

// Someone took their picture down, so there is nothing to ask for.
pub fn forget_avatar(store: &Store, id: &str) -> rusqlite::Result<()> {
    let old_path = store.avatar(id)?.and_then(|saved| saved.path);

    store.save_avatar(
        id,
        &SavedAvatar {
            picture_id: None,
            path: None,
            checked_at: chrono::Utc::now().timestamp(),
        },
    )?;

    remove_file(old_path);

    Ok(())
}

// An error means "ask again later", it is never stored as missing.
pub async fn fetch_avatar(
    client: Arc<Client>,
    store: Arc<Store>,
    id: String,
) -> Result<FetchedAvatar, String> {
    let account = store.account().await;
    let _permit = LOOKUPS.acquire().await.map_err(|error| error.to_string())?;

    wait_while_blocked().await;

    // the wait can be long
    drop(store.hold_account(account).await?);

    let result = look_up(&client, &store, account, &id).await;

    tokio::time::sleep(PAUSE_BETWEEN).await;

    result
}

async fn wait_while_blocked() {
    loop {
        let blocked_until = *BLOCKED_UNTIL.lock().await;

        match blocked_until {
            Some(end) if end > Instant::now() => tokio::time::sleep_until(end).await,
            _ => return,
        }
    }
}

async fn look_up(
    client: &Client,
    store: &Store,
    account: u64,
    id: &str,
) -> Result<FetchedAvatar, String> {
    let saved = store.avatar(id).map_err(|error| error.to_string())?;
    let old_path = saved.as_ref().and_then(|saved| saved.path.clone());

    // whatsapp sends no address for a picture it thinks is already here
    let known_id = saved
        .as_ref()
        .filter(|saved| saved.path.as_ref().is_some_and(|path| path.exists()))
        .and_then(|saved| saved.picture_id.as_deref());

    let answer = ask(client, id, ProfilePictureType::Preview, known_id).await?;

    let now = chrono::Utc::now().timestamp();
    let save = |picture_id: Option<String>, path: Option<PathBuf>| {
        let avatar = SavedAvatar {
            picture_id,
            path,
            checked_at: now,
        };

        store
            .save_avatar(id, &avatar)
            .map_err(|error| error.to_string())
    };

    match answer {
        ProfilePictureLookup::Found(found) => {
            let bytes = download(client, found.url).await?;
            let picture = decode(bytes.clone(), picture::decode_avatar).await?;

            let path = paths::media_file(&format!("avatar{id}"), &found.id, "jpg");
            let _account = store.hold_account(account).await?;

            tokio::fs::write(&path, bytes)
                .await
                .map_err(|error| error.to_string())?;
            save(Some(found.id), Some(path.clone()))?;

            if old_path.as_ref() != Some(&path) {
                remove_file(old_path);
            }

            Ok(FetchedAvatar::New(picture))
        }
        ProfilePictureLookup::Unchanged if known_id.is_some() => {
            let _account = store.hold_account(account).await?;
            save(known_id.map(str::to_string), old_path)?;

            Ok(FetchedAvatar::Unchanged)
        }
        ProfilePictureLookup::NotFound | ProfilePictureLookup::NotAuthorized => {
            let _account = store.hold_account(account).await?;
            save(None, None)?;
            remove_file(old_path);

            Ok(FetchedAvatar::Missing)
        }
        _ => Err("whatsapp gave no usable answer".into()),
    }
}

// for the page about someone, only kept while that is open
pub async fn load_large_avatar(client: Arc<Client>, id: String) -> Result<Option<Handle>, String> {
    load_full_size(client, id, picture::decode_large_avatar).await
}

// with its corners
pub async fn load_whole_avatar(client: Arc<Client>, id: String) -> Result<Option<Handle>, String> {
    const LONGEST_SIDE: u32 = 960;

    load_full_size(client, id, |bytes| picture::decode_within(bytes, LONGEST_SIDE)).await
}

async fn load_full_size(
    client: Arc<Client>,
    id: String,
    decoder: fn(&[u8]) -> Result<Handle, String>,
) -> Result<Option<Handle>, String> {
    let _permit = LOOKUPS.acquire().await.map_err(|error| error.to_string())?;

    wait_while_blocked().await;

    let answer = ask(&client, &id, ProfilePictureType::Full, None).await?;

    let ProfilePictureLookup::Found(found) = answer else {
        return Ok(None);
    };

    let bytes = download(&client, found.url).await?;

    decode(bytes, decoder).await.map(Some)
}

async fn decode(
    bytes: Vec<u8>,
    decoder: fn(&[u8]) -> Result<Handle, String>,
) -> Result<Handle, String> {
    tokio::task::spawn_blocking(move || decoder(&bytes))
        .await
        .map_err(|error| error.to_string())?
}

async fn ask(
    client: &Client,
    id: &str,
    size: ProfilePictureType,
    known_id: Option<&str>,
) -> Result<ProfilePictureLookup, String> {
    let jid: Jid = id.parse().map_err(|_| format!("{id} is not an address"))?;
    let request = ProfilePictureRequest::new(target_of(&jid), size).existing_id(known_id);

    match client.pictures().lookup(request).await {
        Ok(answer) => Ok(answer),
        Err(error) => {
            block_when_too_many(&error).await;

            Err(error.to_string())
        }
    }
}

fn target_of(jid: &Jid) -> ProfilePictureTarget<'_> {
    if jid.is_group() {
        ProfilePictureTarget::Group(jid)
    } else {
        ProfilePictureTarget::Contact(jid)
    }
}

async fn block_when_too_many(error: &ContactError) {
    let Some(rejection) = error.server_rejection() else {
        return;
    };

    if rejection.code != TOO_MANY_REQUESTS {
        return;
    }

    let block = rejection
        .backoff
        .map_or(DEFAULT_BLOCK, |seconds| Duration::from_secs(seconds.into()));

    log::warn!("asked for too many profile pictures, waiting {block:?}");
    *BLOCKED_UNTIL.lock().await = Some(Instant::now() + block);
}

async fn download(client: &Client, url: String) -> Result<Vec<u8>, String> {
    if !url.starts_with("https://") {
        return Err("the picture has an unsafe address".into());
    }

    let http = client.http_client().clone();

    let read = move || {
        let response = http
            .execute_streaming(HttpRequest::get(url))
            .map_err(|error| error.to_string())?;

        if response.status_code != 200 {
            return Err(format!("the server answered {}", response.status_code));
        }

        // one byte more than allowed shows that there was more
        let mut bytes = Vec::new();
        response
            .body
            .take(LARGEST_FILE + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| error.to_string())?;

        if bytes.len() as u64 > LARGEST_FILE {
            return Err("the picture is too big".into());
        }

        Ok(bytes)
    };

    tokio::time::timeout(DOWNLOAD_LIMIT, tokio::task::spawn_blocking(read))
        .await
        .map_err(|_| "the download took too long".to_string())?
        .map_err(|error| error.to_string())?
}

fn remove_file(path: Option<PathBuf>) {
    let Some(path) = path else {
        return;
    };

    if let Err(error) = std::fs::remove_file(path) {
        log::warn!("failed to remove an old picture: {error}");
    }
}
