use std::collections::HashSet;
use std::sync::Arc;

use whatsapp_rust::SecurityCodeVersion;
use whatsapp_rust::prelude::{Client, Jid};

use super::profile::load_new_about;
use crate::store::Store;

// ids as the store knows them
pub async fn load_blocked(
    client: Arc<Client>,
    store: Arc<Store>,
) -> Result<HashSet<String>, String> {
    let entries = client
        .blocking()
        .get_blocklist()
        .await
        .map_err(|error| error.to_string())?;
    let mut blocked = HashSet::new();

    for entry in entries {
        let id = store
            .resolve(&entry.jid.to_non_ad_string())
            .map_err(|error| error.to_string())?;

        blocked.insert(id);
    }

    Ok(blocked)
}

pub async fn set_blocked(client: Arc<Client>, id: String, is_blocked: bool) -> Result<(), String> {
    let person = read_id(&id)?;

    let answer = if is_blocked {
        client.blocking().block(&person).await
    } else {
        client.blocking().unblock(&person).await
    };

    answer.map_err(|error| error.to_string())
}

// what someone wrote about themselves, none when it is hidden from me or empty
pub async fn load_about(client: Arc<Client>, id: String) -> Result<Option<String>, String> {
    match load_new_about(&client, &id).await {
        Ok(Some(about)) => return Ok(Some(about)),
        Ok(None) => {}
        Err(error) => log::warn!("failed to load an about of the newer kind: {error}"),
    }

    let person = read_id(&id)?;
    let people = client
        .contacts()
        .get_user_info(&[person])
        .await
        .map_err(|error| error.to_string())?;
    let about = people.into_values().find_map(|info| info.status);

    Ok(about.filter(|about| !about.trim().is_empty()))
}

// 60 digits that are the same on both phones when nobody sits in between
pub async fn load_security_code(client: Arc<Client>, id: String) -> Result<String, String> {
    let person = read_id(&id)?;

    // phones count by number, only someone without a known number has the newer kind
    let version = if person.is_pn() {
        SecurityCodeVersion::V3
    } else {
        SecurityCodeVersion::V4
    };

    client
        .signal()
        .security_code(&person, version)
        .await
        .map_err(|error| error.to_string())
}

pub fn read_id(id: &str) -> Result<Jid, String> {
    id.parse().map_err(|_| format!("{id} is not an address"))
}
