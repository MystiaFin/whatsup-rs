use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;
use whatsapp_rust::download::MediaType;
use whatsapp_rust::prelude::{Client, Event, Jid, ProtoMessage, wa};
use whatsapp_rust::types::events::{EventHandler, EventInterest, EventKind};
use whatsapp_rust::upload::UploadOptions;
use whatsapp_rust::{MessageId, SendError, SendOptions, SendRequest};

use super::content::{self, Content};
use super::message::{load_original, rebuild};
use super::timer::find_timer;
use super::write::Problem;
use crate::store::{Original, Sent, Store};

// whatsapp answers within a second, unless the connection is gone and nobody noticed yet
const ANSWER_LIMIT: Duration = Duration::from_secs(30);
const PAUSE: Duration = Duration::from_secs(5);
const MOST_TRIES: u32 = 3;

// how sending one message ended
#[derive(Debug, Clone, PartialEq)]
pub enum SendResult {
    Sent,
    // failed or deleted meanwhile, it only goes out when the user asks for it
    Refused,
    // still waiting, it goes out with the next connection
    Interrupted,
}

enum Failure {
    // the same thing can work in a moment
    Passing(String),
    Lasting(String),
    // sent, failed or deleted meanwhile
    Dropped,
}

impl<T: Into<Problem>> From<T> for Failure {
    fn from(problem: T) -> Self {
        Failure::Lasting(problem.into().to_string())
    }
}

/*
 * whatsapp has a message once it answers, not once it left this computer. until then the
 * message stays unsent, and goes out again with the same id. phones show an id only once
 */
pub async fn send_unsent(
    client: Arc<Client>,
    store: Arc<Store>,
    chat: String,
    id: String,
) -> SendResult {
    let mut problem = String::new();

    for _ in 0..MOST_TRIES {
        match try_to_send(&client, &store, &chat, &id).await {
            Ok(()) => return SendResult::Sent,
            Err(Failure::Dropped) => return SendResult::Refused,
            Err(Failure::Lasting(lasting)) => {
                problem = lasting;
                break;
            }
            Err(Failure::Passing(passing)) => {
                log::info!("a message has to wait: {passing}");
                problem = passing;
            }
        }

        if !client.is_logged_in() {
            return SendResult::Interrupted;
        }

        tokio::time::sleep(PAUSE).await;
    }

    log::warn!("a message was not sent: {problem}");

    // without this mark it would be sent again and again
    if let Err(error) = store.fail_send(&chat, &id) {
        log::error!("failed to mark a message as failed: {error}");

        return SendResult::Interrupted;
    }

    SendResult::Refused
}

async fn try_to_send(
    client: &Client,
    store: &Store,
    chat: &str,
    id: &str,
) -> Result<(), Failure> {
    check_waiting(store, chat, id)?;

    let original = load_original(store, chat, id)?;
    let mut message = rebuild(&original).ok_or("nothing is stored to send it again")?;

    upload_file(client, &original, &mut message).await?;

    let timer = find_timer(client, store, chat)
        .await?
        .filter(|seconds| *seconds > 0);
    let mut options = SendOptions::default().with_message_id(MessageId::new(id)?);

    // without this the message would stay for ever in a chat where all others disappear
    if let Some(seconds) = timer {
        options = options.with_ephemeral_expiration(seconds);
    }

    // it can be deleted during a long upload
    check_waiting(store, chat, id)?;

    // before sending, the answer can be faster than the next line
    let (watcher, mut answers) = AnswerWatcher::new(id);
    let _watching = client.subscribe_handler(Arc::new(watcher));

    let to: Jid = original.target.address.parse()?;
    let request = SendRequest::new(&to, message).with_options(options);
    let sent = client.send(request).await.map_err(read_failure)?;

    wait_for_answer(&mut answers).await?;

    let keys = read_keys(&sent.message);

    store.finish_send(
        chat,
        id,
        &Sent {
            proto: &sent.message.encode_to_vec(),
            keys: keys.as_deref(),
            timer,
        },
    )?;

    Ok(())
}

fn check_waiting(store: &Store, chat: &str, id: &str) -> Result<(), Failure> {
    if store.is_waiting(chat, id)? {
        return Ok(());
    }

    Err(Failure::Dropped)
}

// a forwarded file is already there
async fn upload_file(
    client: &Client,
    original: &Original,
    message: &mut wa::Message,
) -> Result<(), Failure> {
    let Some(image) = message.image_message.as_option_mut() else {
        return Ok(());
    };

    if image.media_key.is_some() {
        return Ok(());
    }

    let path = original.media_path.as_deref().ok_or("the file is gone")?;
    let bytes = tokio::fs::read(Path::new(path)).await?;

    let upload = client
        .upload(bytes, MediaType::Image, UploadOptions::new())
        .await
        .map_err(|error| Failure::Passing(error.to_string()))?;

    image.url = Some(upload.url);
    image.direct_path = Some(upload.direct_path);
    image.media_key = Some(upload.media_key.to_vec());
    image.media_key_timestamp = Some(upload.media_key_timestamp);
    image.file_sha256 = Some(upload.file_sha256.to_vec());
    image.file_enc_sha256 = Some(upload.file_enc_sha256.to_vec());
    image.file_length = Some(upload.file_length);

    Ok(())
}

fn read_keys(message: &wa::Message) -> Option<Vec<u8>> {
    match content::read(message) {
        Content::Show(shown) => shown.media?.proto,
        _ => None,
    }
}

fn read_failure(error: SendError) -> Failure {
    let is_passing = matches!(
        error,
        SendError::Client(_)
            | SendError::Iq(_)
            | SendError::NotLoggedIn
            // the library has asked for the devices again by now
            | SendError::NoRecipientDevice(_)
            | SendError::PrimaryDeviceRejected(_)
            | SendError::RequiredSenderKeyDistribution(_)
    );

    if is_passing {
        return Failure::Passing(error.to_string());
    }

    Failure::Lasting(error.to_string())
}

// what whatsapp says about one message. a code when it does not take it
type Answer = Result<(), String>;

// told by the library while it reads, the usual events can wait behind a long history
struct AnswerWatcher {
    id: String,
    answers: mpsc::Sender<Answer>,
}

impl AnswerWatcher {
    fn new(id: &str) -> (Self, mpsc::Receiver<Answer>) {
        let (answers, receiver) = mpsc::channel(1);
        let watcher = Self {
            id: String::from(id),
            answers,
        };

        (watcher, receiver)
    }
}

impl EventHandler for AnswerWatcher {
    fn handle_event(&self, event: Arc<Event>) {
        let Event::ServerAck(ack) = &*event else {
            return;
        };

        let is_for_message = ack.class.as_deref().is_none_or(|class| class == "message");

        if ack.id != self.id || !is_for_message {
            return;
        }

        let answer = match &ack.error {
            Some(code) => Err(code.clone()),
            None => Ok(()),
        };

        // only the first one counts
        let _ = self.answers.try_send(answer);
    }

    fn interest(&self) -> EventInterest {
        EventInterest::of(&[EventKind::ServerAck])
    }
}

async fn wait_for_answer(answers: &mut mpsc::Receiver<Answer>) -> Result<(), Failure> {
    match tokio::time::timeout(ANSWER_LIMIT, answers.recv()).await {
        Ok(Some(Ok(()))) => Ok(()),
        Ok(Some(Err(code))) => Err(Failure::Lasting(format!("whatsapp answered {code}"))),
        Ok(None) | Err(_) => Err(Failure::Passing(String::from("whatsapp did not answer"))),
    }
}
