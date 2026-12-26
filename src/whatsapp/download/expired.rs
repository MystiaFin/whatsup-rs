use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use whatsapp_rust::{Client, MediaRetryResult, MediaReuploadRequest};

use super::super::message::{Address, load_original};
use crate::store::Store;

// without a click. the phone can be off, and it sends for each of them
const MOST_TRIES: u8 = 2;

// how often the phone was asked for a message since the app started
static TRIES: Mutex<Option<HashMap<String, u8>>> = Mutex::new(None);

pub enum FetchProblem {
    // the server does not have the file any more
    Expired,
    Other(String),
}

// a file that expired is asked for once more, everything else is a failure
pub async fn fetch_or_ask<Found, Again>(
    fetch: impl Future<Output = Result<Found, FetchProblem>>,
    ask_phone: impl Future<Output = Result<String, String>>,
    fetch_from: impl FnOnce(String) -> Again,
) -> Result<Found, String>
where
    Again: Future<Output = Result<Found, FetchProblem>>,
{
    match fetch.await {
        Ok(found) => return Ok(found),
        Err(FetchProblem::Other(problem)) => return Err(problem),
        Err(FetchProblem::Expired) => {}
    }

    let new_place = ask_phone.await?;

    fetch_from(new_place).await.map_err(|problem| match problem {
        FetchProblem::Expired => String::from("the file expired again"),
        FetchProblem::Other(problem) => problem,
    })
}

// returns where the phone put the file
pub async fn ask_phone(
    client: &Client,
    store: &Store,
    chat: &str,
    id: &str,
    media_key: &[u8],
    is_wanted: bool,
) -> Result<String, String> {
    if !is_wanted && !may_try(id) {
        return Err(String::from("the phone was already asked for this file"));
    }

    let media_key: &[u8; 32] = media_key
        .try_into()
        .map_err(|_| String::from("the key of the file is broken"))?;

    let original = load_original(store, chat, id).map_err(|error| error.to_string())?;
    let address = Address::read(&original.target).map_err(|error| error.to_string())?;
    let request = MediaReuploadRequest {
        target: address.reference().map_err(|error| error.to_string())?,
        media_key,
    };

    let answer = client
        .media_reupload()
        .request(&request)
        .await
        .map_err(|error| error.to_string())?;

    match answer {
        MediaRetryResult::Success { direct_path, .. } => Ok(direct_path),
        other => Err(format!("the phone does not have the file: {other:?}")),
    }
}

fn may_try(id: &str) -> bool {
    let mut tries = TRIES.lock().unwrap_or_else(PoisonError::into_inner);
    let count = tries
        .get_or_insert_default()
        .entry(String::from(id))
        .or_default();

    if *count >= MOST_TRIES {
        return false;
    }

    *count += 1;

    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU8, Ordering};

    async fn fetch_with(first: Result<Vec<u8>, FetchProblem>) -> (Result<Vec<u8>, String>, u8) {
        let question_count = AtomicU8::new(0);

        let ask = async {
            question_count.fetch_add(1, Ordering::Relaxed);

            Ok(String::from("/new/place"))
        };
        let result = fetch_or_ask(async { first }, ask, |place| async move {
            assert_eq!(place, "/new/place");

            Ok(vec![2])
        })
        .await;

        (result, question_count.into_inner())
    }

    #[tokio::test]
    async fn only_an_expired_file_is_asked_for_and_only_once() {
        assert_eq!(fetch_with(Ok(vec![1])).await, (Ok(vec![1]), 0));
        assert_eq!(
            fetch_with(Err(FetchProblem::Expired)).await,
            (Ok(vec![2]), 1)
        );

        let no_network = FetchProblem::Other(String::from("no network"));
        assert_eq!(
            fetch_with(Err(no_network)).await,
            (Err(String::from("no network")), 0)
        );
    }

    #[test]
    fn the_phone_is_left_alone_after_a_few_tries() {
        assert!(may_try("a message of this test"));
        assert!(may_try("a message of this test"));
        assert!(!may_try("a message of this test"));
        assert!(may_try("another message of this test"));
    }
}
