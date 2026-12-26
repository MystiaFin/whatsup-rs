use std::sync::Arc;

use whatsapp_rust::prelude::{Client, Jid};
use whatsapp_rust::{
    GroupCreateOptions, GroupParticipantOptions, GroupSubject, UsernameLookup,
};

use super::people::read_id;
use crate::store::Store;

const SHORTEST_NUMBER: usize = 7;
const LONGEST_NUMBER: usize = 15;

// the digits of a number with its country, none when it cannot be one
pub fn read_number(text: &str) -> Option<String> {
    let is_known = |letter: char| letter.is_ascii_digit() || " +-().".contains(letter);

    if !text.trim().chars().all(is_known) {
        return None;
    }

    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    // no country begins with a zero, but numbers inside of one do
    let is_whole = !digits.starts_with('0') || digits.starts_with("00");
    let digits = String::from(digits.trim_start_matches('0'));

    (is_whole && (SHORTEST_NUMBER..=LONGEST_NUMBER).contains(&digits.len())).then_some(digits)
}

// the id of the chat with this number, none when it is not on whatsapp
pub async fn find_number(
    client: Arc<Client>,
    store: Arc<Store>,
    digits: String,
) -> Result<Option<String>, String> {
    let answers = client
        .contacts()
        .is_on_whatsapp(&[Jid::pn(digits)])
        .await
        .map_err(|error| error.to_string())?;

    let Some(found) = answers.into_iter().find(|answer| answer.is_registered) else {
        return Ok(None);
    };

    let phone = if found.jid.is_pn() { Some(&found.jid) } else { found.pn_jid.as_ref() };
    let private = if found.jid.is_lid() { Some(&found.jid) } else { found.lid.as_ref() };

    keep_ids(&store, phone, private).map(Some)
}

// whatsapp can keep the person behind a name to itself, that counts as not found
pub async fn find_username(
    client: Arc<Client>,
    store: Arc<Store>,
    username: String,
) -> Result<Option<String>, String> {
    let answer = client
        .contacts()
        .find_by_username(&username, None)
        .await
        .map_err(|error| error.to_string())?;

    let UsernameLookup::Found(user) = answer else {
        return Ok(None);
    };

    keep_ids(&store, user.pn_jid.as_ref(), Some(&user.jid)).map(Some)
}

// the phone number is the better id, the private one leads to it from now on
fn keep_ids(store: &Store, phone: Option<&Jid>, private: Option<&Jid>) -> Result<String, String> {
    let phone = phone.map(Jid::to_non_ad_string);
    let private = private.map(Jid::to_non_ad_string);

    if let (Some(phone), Some(private)) = (&phone, &private) {
        store.link_ids(private, phone).map_err(|error| error.to_string())?;
    }

    phone.or(private).ok_or_else(|| String::from("whatsapp found someone without an id"))
}

#[derive(Debug, Clone)]
pub struct ContactToSave {
    pub id: String,
    pub first_name: String,
    pub last_name: String,
    // also in the address book of the phone
    pub is_on_phone: bool,
}

pub async fn save_contact(
    client: Arc<Client>,
    store: Arc<Store>,
    contact: ContactToSave,
) -> Result<(), String> {
    let full_name = format!("{} {}", contact.first_name, contact.last_name);
    let full_name = String::from(full_name.trim());
    let person = read_id(&contact.id)?;

    client
        .chat_actions()
        .save_contact(
            &person,
            Some(full_name.clone()),
            Some(contact.first_name),
            contact.is_on_phone,
        )
        .await
        .map_err(|error| error.to_string())?;

    store
        .set_full_name(&contact.id, &full_name)
        .map_err(|error| error.to_string())
}

#[derive(Debug, Clone)]
pub struct GroupToCreate {
    pub name: String,
    pub members: Vec<String>,
    // a square jpeg
    pub picture: Option<Vec<u8>>,
    // seconds, 0 for ever
    pub timer: u32,
}

pub struct CreatedGroup {
    pub id: String,
    // the group is there, only its picture is not
    pub lacks_picture: bool,
}

pub async fn create_group(
    client: Arc<Client>,
    store: Arc<Store>,
    group: GroupToCreate,
) -> Result<CreatedGroup, String> {
    // checks the length
    GroupSubject::new(group.name.clone()).map_err(|error| error.to_string())?;

    let mut members = Vec::new();

    for member in &group.members {
        members.push(GroupParticipantOptions::new(read_id(member)?));
    }

    let options = GroupCreateOptions::new(group.name.clone())
        .with_participants(members)
        .with_ephemeral_expiration(group.timer);

    let created = client
        .groups()
        .create_group(options)
        .await
        .map_err(|error| error.to_string())?;
    let address = created.metadata.id;
    let id = address.to_non_ad_string();
    let now = chrono::Utc::now().timestamp();

    store
        .add_empty_chat(&id, &group.name, now)
        .and_then(|()| store.set_timer(&id, group.timer, now))
        .map_err(|error| error.to_string())?;

    let mut lacks_picture = false;

    if let Some(picture) = group.picture
        && let Err(error) = client.groups().set_profile_picture(address, picture).await
    {
        log::warn!("failed to give a new group its picture: {error}");
        lacks_picture = true;
    }

    Ok(CreatedGroup { id, lacks_picture })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_needs_its_country() {
        assert_eq!(read_number("+62 812-0000-0000").as_deref(), Some("6281200000000"));
        assert_eq!(read_number("0062 (812) 00000000").as_deref(), Some("6281200000000"));

        for text in ["0812 0000 0000", "12345", "Budi 6281200000", "", "1234567890123456"] {
            assert_eq!(read_number(text), None, "{text}");
        }
    }
}
