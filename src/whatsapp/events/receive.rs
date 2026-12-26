use std::error::Error;
use std::sync::Arc;

use whatsapp_rust::prelude::{Client, InboundMessage, Jid};
use whatsapp_rust::types::events::{DecryptFailMode, UnavailableType, UndecryptableMessage};
use whatsapp_rust::types::message::{MessageCategory, MessageInfo};
use whatsapp_rust::wacore_binary::JidExt;

use super::super::content::{self, Content};
use super::super::{Incoming, MediaRequest, Update};
use super::Outcome;
use crate::store::{Kind, ME, NewMessage, Store};

type Problem = Box<dyn Error + Send + Sync>;

pub async fn receive(
    inbound: &InboundMessage,
    client: &Arc<Client>,
    store: &Arc<Store>,
) -> Outcome {
    let info = &inbound.info;
    let source = &info.source;

    if !belongs_to_chat(info) {
        return Ok(None);
    }

    link_ids(info, client, store).await?;

    let sender = source.sender.to_non_ad_string();

    if !source.is_from_me {
        store.set_push_name(&sender, &info.push_name)?;
    }

    learn_timer(inbound, store)?;

    let shown = match content::read(&inbound.message) {
        Content::Show(shown) => shown,
        Content::Nothing => return Ok(None),
        change => {
            apply_change(change, info, store)?;

            return Ok(Some(Update::ChatsChanged));
        }
    };

    let words = String::from(shown.words());
    let message = NewMessage {
        chat: source.chat.to_non_ad_string(),
        id: info.id.to_string(),
        sender: sender.clone(),
        from_me: source.is_from_me,
        ..content::to_store(&inbound.message, shown, info.timestamp.as_secs())
    };

    if !store.add_message(&message)? {
        return Ok(None);
    }

    let chat = store.resolve(&message.chat)?;

    if message.kind.has_file() || message.kind == Kind::Sticker {
        fetch_media(client, store, &chat, &message.id);
    }

    if source.is_from_me {
        return Ok(Some(Update::ChatsChanged));
    }

    let mentions_me = content::mentions_any(&inbound.message, &own_ids(client));

    store.add_unread(&chat, mentions_me)?;

    // messages from while the app was closed would all pop up at once
    if info.is_offline {
        return Ok(Some(Update::ChatsChanged));
    }

    let mentioned = content::read_mentioned(&inbound.message);
    let words = store.name_mentions(&words, Some(&mentioned))?;
    let preview = content::preview(&words, message.kind);
    let body = if source.is_group {
        format!("{}: {preview}", store.display_name(&sender)?)
    } else {
        String::from(preview)
    };

    announce(chat, body, store)
}

fn announce(chat: String, body: String, store: &Store) -> Outcome {
    Ok(Some(Update::NewMessage(Incoming {
        title: store.chat_name(&chat)?,
        muted: store.is_muted(&chat, chrono::Utc::now().timestamp())?,
        body,
        chat,
    })))
}

// shows that something was said, the message itself often follows later
pub async fn receive_undecryptable(
    undecryptable: &UndecryptableMessage,
    client: &Client,
    store: &Store,
) -> Outcome {
    let info = &undecryptable.info;

    if !belongs_to_chat(info) || undecryptable.decrypt_fail_mode == DecryptFailMode::Hide {
        return Ok(None);
    }

    link_ids(info, client, store).await?;

    let kind = match undecryptable.unavailable_type {
        UnavailableType::ViewOnce => Kind::ViewOnce,
        UnavailableType::Bot | UnavailableType::Hosted => Kind::Unsupported,
        _ => Kind::Waiting,
    };

    store.add_message(&NewMessage {
        chat: info.source.chat.to_non_ad_string(),
        id: info.id.to_string(),
        sender: info.source.sender.to_non_ad_string(),
        from_me: info.source.is_from_me,
        kind,
        sent_at: info.timestamp.as_secs(),
        ..NewMessage::default()
    })?;

    Ok(Some(Update::ChatsChanged))
}

// status updates, channels and talk between my own devices have no chat here
fn belongs_to_chat(info: &MessageInfo) -> bool {
    let chat = &info.source.chat;

    !chat.is_status_broadcast()
        && !chat.is_newsletter()
        && info.category != MessageCategory::Peer
}

// something that happens to a message or a chat that is already here
fn apply_change(change: Content, info: &MessageInfo, store: &Store) -> Result<(), Problem> {
    let source = &info.source;
    let chat = source.chat.to_non_ad_string();
    let sender = source.sender.to_non_ad_string();
    let from_me = source.is_from_me;
    let sent_at = info.timestamp.as_secs();

    match change {
        Content::Edit { id, text } => store.edit_message(&chat, &id, &sender, from_me, &text)?,
        Content::Delete { id } => store.delete_message(&chat, &id, &sender, from_me)?,
        Content::React { id, emoji } => {
            let reacting = if from_me { ME } else { &sender };

            store.set_reaction(&chat, &id, reacting, &emoji)?;
        }
        Content::Pin {
            id,
            duration_seconds,
        } => {
            let pinned_until = duration_seconds.map_or(0, |duration| sent_at + duration);

            store.set_pinned_until(&chat, &id, pinned_until)?;
        }
        Content::Keep { id, is_kept } => store.set_kept(&chat, &id, is_kept)?,

        // any member could write this in a group, there the server announces it
        Content::Timer(timer) if !source.is_group => {
            let set_at = i64::min(timer.set_at.unwrap_or(sent_at), sent_at);

            store.set_timer(&chat, timer.seconds, set_at)?;
        }
        Content::Timer(_) | Content::Show(_) | Content::Nothing => {}
    }

    Ok(())
}

// each message says how long the chat keeps its messages
fn learn_timer(inbound: &InboundMessage, store: &Store) -> Result<(), Problem> {
    let source = &inbound.info.source;

    if source.is_group {
        return Ok(());
    }

    let Some(timer) = content::read_timer(&inbound.message) else {
        return Ok(());
    };

    // a clock that runs ahead must not block later changes
    let sent_at = inbound.info.timestamp.as_secs();
    let set_at = i64::min(timer.set_at.unwrap_or(0), sent_at);

    store.set_timer(&source.chat.to_non_ad_string(), timer.seconds, set_at)?;

    Ok(())
}

// my phone number and my private id
fn own_ids(client: &Client) -> Vec<String> {
    let ids = [client.pn(), client.lid()];

    ids.into_iter()
        .flatten()
        .map(|id| id.to_non_ad_string())
        .collect()
}

async fn link_ids(info: &MessageInfo, client: &Client, store: &Store) -> Result<(), Problem> {
    let source = &info.source;

    link(&source.sender, source.sender_alt.as_ref(), client, store).await?;

    if !source.is_group {
        link(&source.chat, source.recipient_alt.as_ref(), client, store).await?;
    }

    Ok(())
}

// Learns the phone number behind a private id, so one person stays one chat.
async fn link(
    id: &Jid,
    other_id: Option<&Jid>,
    client: &Client,
    store: &Store,
) -> Result<(), Problem> {
    if !id.is_lid() {
        return Ok(());
    }

    let lid = id.to_non_ad_string();

    if let Some(phone) = other_id.filter(|other| other.is_pn()) {
        store.link_ids(&lid, &phone.to_non_ad_string())?;

        return Ok(());
    }

    let is_known = store.resolve(&lid)? != lid;

    if is_known {
        return Ok(());
    }

    if let Some(entry) = client.get_lid_pn_entry(id).await? {
        let phone = Jid::pn(&*entry.phone_number);

        store.link_ids(&lid, &phone.to_non_ad_string())?;
    }

    Ok(())
}

// a photo is there right away when its chat is opened
fn fetch_media(client: &Arc<Client>, store: &Arc<Store>, chat: &str, id: &str) {
    let request = MediaRequest {
        client: Some(client.clone()),
        store: store.clone(),
        chat: String::from(chat),
        id: String::from(id),
        is_wanted: false,
    };

    // a slow download must not hold back the next message
    tokio::spawn(async move {
        if let Err(problem) = request.load_file().await {
            // it is tried again when the message comes on screen
            log::info!("a file was not downloaded: {problem:?}");
        }
    });
}
