use std::path::PathBuf;
use std::sync::Arc;

use whatsapp_rust::prelude::Client;
use whatsapp_rust::usync::{
    UsyncContext, UsyncMode, UsyncProtocol, UsyncProtocolKind, UsyncProtocolResult, UsyncQuery, UsyncUser,
};
use whatsapp_rust::{PushNameOutcome, TextStatusExpiry};

use super::media::prepare_avatar;
use super::people::read_id;
use crate::store::Store;

type Problem = Box<dyn std::error::Error + Send + Sync>;

#[derive(Debug, Clone)]
pub struct Username {
    pub name: String,
    // whatsapp keeps it for me, but nobody can use it yet
    pub is_reserved: bool,
}

pub async fn load_username(client: Arc<Client>) -> Result<Option<Username>, Problem> {
    let Some(answer) = client.mex().get_username().await? else {
        return Ok(None);
    };
    let is_reserved = answer.state.as_deref() == Some("RESERVED");

    Ok(answer.username.map(|name| Username { name, is_reserved }))
}

pub async fn set_own_name(client: Arc<Client>, name: String) -> Result<(), Problem> {
    if let PushNameOutcome::SyncPending { source } = client.profile().set_push_name(&name).await? {
        log::warn!("my new name did not reach my other devices yet: {source}");
    }

    Ok(())
}

// an empty one removes it
pub async fn set_own_about(client: Arc<Client>, about: String) -> Result<(), Problem> {
    let profile = client.profile();

    if about.is_empty() {
        profile.clear_text_status().await?;
    } else {
        profile
            .set_text_status(&about, None, TextStatusExpiry::Never)
            .await?;
    }

    Ok(())
}

pub async fn set_own_picture(
    client: Arc<Client>,
    store: Arc<Store>,
    id: String,
    file: PathBuf,
) -> Result<(), Problem> {
    let picture = tokio::task::spawn_blocking(move || prepare_avatar(file)).await??;

    client.profile().set_profile_picture(picture).await?;
    store.expire_avatar(&id)?;

    Ok(())
}

// what the phone and whatsapp web write today, the older kind of about does not know of it
pub(super) async fn load_new_about(client: &Client, id: &str) -> Result<Option<String>, Problem> {
    let query = UsyncQuery::new(
        UsyncMode::Query,
        UsyncContext::Interactive,
        vec![UsyncProtocol::TextStatus],
        vec![UsyncUser::from_jid(read_id(id)?)],
    )?;
    let answer = client.query_usync(query).await?;

    let about = answer
        .users
        .iter()
        .find_map(|user| user.protocol(UsyncProtocolKind::TextStatus));

    let Some(UsyncProtocolResult::TextStatus(about)) = about else {
        return Ok(None);
    };

    let words = about.value().map(|about| {
        let parts = [about.emoji.as_deref(), about.text.as_deref()];

        parts.into_iter().flatten().collect::<Vec<_>>().join(" ")
    });

    Ok(words.filter(|words| !words.trim().is_empty()))
}
