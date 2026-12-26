use std::error::Error;
use std::path::PathBuf;
use std::sync::Arc;

use whatsapp_rust::prelude::{Client, Jid};
use whatsapp_rust::{
    GroupDescription, GroupMetadata, GroupParticipant, GroupSubject, ParticipantChangeResponse,
    PreviousDescription,
};

use super::media::prepare_avatar;
use crate::store::Store;

type Problem = Box<dyn Error + Send + Sync>;

// what the server knows about a group, only kept while its chat is open
#[derive(Debug, Clone, Default)]
pub struct Group {
    // none when the server does not say
    pub description: Option<String>,
    // empty when the server does not say
    pub created_by: String,
    // unix seconds, none when the server does not say
    pub created_at: Option<i64>,
    // the name, the picture and the description
    pub i_can_edit: bool,
    // admins first
    pub members: Vec<Member>,
    pub i_am_admin: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub id: String,
    // the id the group itself uses, often a private one
    pub address: String,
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
            address: participant.jid.to_non_ad_string(),
            is_admin: participant.participant_type.is_admin(),
            is_me: is_one_of(participant, own_ids),
        });
    }

    members.sort_by_key(|member| (!member.is_admin, member.name.to_lowercase()));

    let i_am_admin = members.iter().any(|member| member.is_me && member.is_admin);
    let i_am_member = members.iter().any(|member| member.is_me);
    let creator = metadata.creator_pn.as_ref().or(metadata.creator.as_ref());

    let created_by = match creator {
        Some(creator) if own_ids.iter().flatten().any(|own_id| is_same(own_id, creator)) => {
            String::from("you")
        }
        Some(creator) => store.display_name(&creator.to_non_ad_string())?,
        None => String::new(),
    };

    save_members(metadata, own_ids, store)?;
    store.set_left(&metadata.id.to_non_ad_string(), !i_am_member)?;

    if let Some(subject) = &metadata.subject {
        store.set_chat_name(&metadata.id.to_non_ad_string(), subject)?;
    }

    Ok(Group {
        description: metadata.description.clone().filter(|text| !text.is_empty()),
        created_by,
        created_at: metadata.creation_time.and_then(|at| i64::try_from(at).ok()),
        i_can_edit: i_am_admin || (i_am_member && !metadata.is_locked),
        i_am_admin,
        members,
    })
}

// tells later which groups i have in common with someone
pub fn save_members(
    metadata: &GroupMetadata,
    own_ids: &[Option<Jid>],
    store: &Store,
) -> rusqlite::Result<()> {
    let mut people = Vec::new();

    for participant in &metadata.participants {
        if !is_one_of(participant, own_ids) {
            people.push(member_id(participant).to_non_ad_string());
        }
    }

    store.set_group_members(&metadata.id.to_non_ad_string(), &people)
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
        is_same(own_id, &participant.jid)
            || participant
                .phone_number
                .as_ref()
                .is_some_and(|phone| is_same(own_id, phone))
    })
}

// the same person, on whatever device
fn is_same(one: &Jid, other: &Jid) -> bool {
    one.to_non_ad_string() == other.to_non_ad_string()
}

// what can be changed about a group, whatsapp refuses what i am not allowed to do
pub struct GroupChange {
    pub client: Arc<Client>,
    pub store: Arc<Store>,
    pub id: String,
}

impl GroupChange {
    fn group(&self) -> Result<Jid, Problem> {
        Ok(self.id.parse()?)
    }

    pub async fn rename(self, name: String) -> Result<(), Problem> {
        let name = GroupSubject::new(name)?;

        self.client.groups().set_subject(self.group()?, name).await?;

        Ok(())
    }

    // an empty one takes it away
    pub async fn describe(self, description: String) -> Result<(), Problem> {
        let description = if description.is_empty() {
            None
        } else {
            Some(GroupDescription::new(description)?)
        };

        self.client
            .groups()
            .set_description(self.group()?, description, PreviousDescription::Resolve)
            .await?;

        Ok(())
    }

    pub async fn set_picture(self, file: PathBuf) -> Result<(), Problem> {
        let picture = tokio::task::spawn_blocking(move || prepare_avatar(file)).await??;

        self.client
            .groups()
            .set_profile_picture(self.group()?, picture)
            .await?;
        self.store.expire_avatar(&self.id)?;

        Ok(())
    }

    pub async fn set_admin(self, member: String, is_admin: bool) -> Result<(), Problem> {
        let group = self.group()?;
        let members = [member.parse()?];
        let groups = self.client.groups();

        let answers = if is_admin {
            groups.promote_participants(group, &members).await?
        } else {
            groups.demote_participants(group, &members).await?
        };

        check(&answers)
    }

    pub async fn remove(self, member: String) -> Result<(), Problem> {
        let members = [member.parse()?];
        let answers = self
            .client
            .groups()
            .remove_participants(self.group()?, &members)
            .await?;

        check(&answers)
    }
}

// the request can succeed while it did nothing for the member
fn check(answers: &[ParticipantChangeResponse]) -> Result<(), Problem> {
    for answer in answers {
        if !answer.is_ok() {
            return Err(format!("whatsapp refused with {:?}", answer.error).into());
        }
    }

    Ok(())
}
