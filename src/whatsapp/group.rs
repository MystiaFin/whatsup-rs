use std::sync::Arc;

use whatsapp_rust::prelude::{Client, Jid};
use whatsapp_rust::{GroupMetadata, GroupParticipant};

use crate::store::Store;

// what the server knows about a group, only kept while its chat is open
#[derive(Debug, Clone, Default)]
pub struct Group {
    // admins first
    pub members: Vec<Member>,
    pub i_am_admin: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub id: String,
    pub name: String,
    pub is_admin: bool,
    pub is_me: bool,
}

pub async fn load_group(
    client: Arc<Client>,
    store: Arc<Store>,
    id: String,
) -> Result<Group, String> {
    let group_id: Jid = id.parse().map_err(|_| String::from("not a group"))?;
    let metadata = client
        .groups()
        .fetch_metadata(&group_id)
        .await
        .map_err(|error| error.to_string())?;
    let own_ids = [client.pn(), client.lid()];

    read_group(&metadata, &own_ids, &store).map_err(|error| error.to_string())
}

fn read_group(
    metadata: &GroupMetadata,
    own_ids: &[Option<Jid>],
    store: &Store,
) -> rusqlite::Result<Group> {
    let mut members = Vec::new();

    for participant in &metadata.participants {
        let id = member_id(participant).to_non_ad_string();

        members.push(Member {
            name: store.display_name(&id)?,
            id,
            is_admin: participant.participant_type.is_admin(),
            is_me: is_one_of(participant, own_ids),
        });
    }

    members.sort_by_key(|member| (!member.is_admin, member.name.to_lowercase()));

    Ok(Group {
        i_am_admin: members.iter().any(|member| member.is_me && member.is_admin),
        members,
    })
}

// a phone number has a name more often than a private id
fn member_id(participant: &GroupParticipant) -> &Jid {
    participant
        .phone_number
        .as_ref()
        .unwrap_or(&participant.jid)
}

fn is_one_of(participant: &GroupParticipant, own_ids: &[Option<Jid>]) -> bool {
    own_ids.iter().flatten().any(|own_id| {
        let own_user = own_id.to_non_ad_string();
        let is_own = |id: &Jid| id.to_non_ad_string() == own_user;

        is_own(&participant.jid) || participant.phone_number.as_ref().is_some_and(is_own)
    })
}
