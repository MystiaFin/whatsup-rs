use std::error::Error;
use std::sync::Arc;

use whatsapp_rust::prelude::{
    Client, Jid, MessageBuilderExt, MessageExt, MessageField, ProtoMessage, wa,
};
use whatsapp_rust::wacore::proto_helpers::build_quote_context_with_info;
use whatsapp_rust::{EditRequest, MessageId, MessageRef, SpamFlow, SpamReportRequest};

pub use whatsapp_rust::PinDuration;

use super::content::{find_mentions, quote_text};
use crate::store::{Kind, ME, OWN_NUMBER, Original, Quote, Status, Store, Target};

type Problem = Box<dyn Error + Send + Sync>;

const DAY_SECONDS: i64 = 24 * 60 * 60;

/*
 * everything here happens to one message that already exists. whatsapp is asked first,
 * the store only follows once it agreed
 */
#[derive(Clone)]
pub struct MessageChange {
    pub client: Arc<Client>,
    pub store: Arc<Store>,
    pub chat: String,
    pub id: String,
}

// a target as the library wants it
pub struct Address {
    chat: Jid,
    // none for one of mine, the library knows who i am
    sender: Option<Jid>,
    id: MessageId,
    from_me: bool,
}

impl Address {
    pub fn read(target: &Target) -> Result<Self, Problem> {
        let sender = if target.sender == ME {
            None
        } else {
            Some(target.sender.parse()?)
        };

        Ok(Self {
            chat: target.address.parse()?,
            sender,
            id: MessageId::new(&target.id)?,
            from_me: target.from_me,
        })
    }

    pub fn reference(&self) -> Result<MessageRef<'_>, Problem> {
        let reference = MessageRef::new(
            &self.chat,
            self.id.clone(),
            self.sender.as_ref(),
            self.from_me,
        )?;

        Ok(reference)
    }
}

pub fn load_original(store: &Store, chat: &str, id: &str) -> Result<Original, Problem> {
    store
        .original(chat, id)?
        .ok_or_else(|| Problem::from("This message is no longer here"))
}

// where the report was asked for
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ReportedFrom {
    Message,
    Chat,
}

impl MessageChange {
    fn load(&self) -> Result<(Original, Address), Problem> {
        let original = load_original(&self.store, &self.chat, &self.id)?;
        let address = Address::read(&original.target)?;

        Ok((original, address))
    }

    // no emoji takes the reaction back
    pub async fn react(self, emoji: String) -> Result<(), Problem> {
        let (_, address) = self.load()?;

        self.client
            .send_reaction(&address.reference()?, &emoji)
            .await?;
        self.store.set_reaction(&self.chat, &self.id, ME, &emoji)?;

        Ok(())
    }

    pub async fn star(self, is_starred: bool) -> Result<(), Problem> {
        let (_, address) = self.load()?;
        let reference = address.reference()?;
        let actions = self.client.chat_actions();

        if is_starred {
            actions.star_message(&reference).await?;
        } else {
            actions.unstar_message(&reference).await?;
        }

        self.store.set_starred(&self.chat, &self.id, is_starred)?;

        Ok(())
    }

    pub async fn pin(self, duration: PinDuration) -> Result<(), Problem> {
        let (_, address) = self.load()?;

        self.client
            .pin_message(&address.reference()?, duration)
            .await?;

        let days = match duration {
            PinDuration::Hours24 => 1,
            PinDuration::Days7 => 7,
            // the app does not offer one without an end
            _ => 30,
        };
        let pinned_until = chrono::Utc::now().timestamp() + days * DAY_SECONDS;

        self.store
            .set_pinned_until(&self.chat, &self.id, pinned_until)?;

        Ok(())
    }

    pub async fn unpin(self) -> Result<(), Problem> {
        let (_, address) = self.load()?;

        self.client.unpin_message(&address.reference()?).await?;
        self.store.set_pinned_until(&self.chat, &self.id, 0)?;

        Ok(())
    }

    pub async fn edit(self, text: String) -> Result<(), Problem> {
        let (original, address) = self.load()?;
        let request = EditRequest::new(address.reference()?, edited(&original, &text));

        self.client.edit_message(request).await?;
        self.store
            .edit_message(&self.chat, &self.id, &original.target.sender, true, &text)?;

        Ok(())
    }

    pub async fn delete_for_everyone(self) -> Result<(), Problem> {
        let (original, address) = self.load()?;
        let target = &original.target;

        self.client.revoke_message(&address.reference()?).await?;
        self.store
            .delete_message(&self.chat, &self.id, &target.sender, target.from_me)?;

        Ok(())
    }

    // on all my devices, the others keep it
    pub async fn delete_for_me(self) -> Result<(), Problem> {
        let (original, address) = self.load()?;

        // one that failed never left this device
        if original.status < Status::Sent {
            self.store.remove_message(&self.chat, &self.id)?;

            return Ok(());
        }

        self.client
            .chat_actions()
            .delete_message_for_me(&address.reference()?, true, Some(original.target.sent_at))
            .await?;
        self.store.remove_message(&self.chat, &self.id)?;

        Ok(())
    }

    // sends the message to whatsapp, the store does not change
    pub async fn report(self, place: ReportedFrom) -> Result<(), Problem> {
        let (original, address) = self.load()?;
        let is_group = self.chat.ends_with("@g.us");
        let group_name = if is_group {
            Some(self.store.chat_name(&self.chat)?)
        } else {
            None
        };

        let request = SpamReportRequest {
            message_id: self.id,
            message_timestamp: u64::try_from(original.target.sent_at)?,
            from_jid: Some(address.chat.clone()),
            participant_jid: address.sender.filter(|_| is_group),
            group_jid: is_group.then_some(address.chat),
            group_subject: group_name,
            spam_flow: match place {
                ReportedFrom::Message => SpamFlow::MessageMenu,
                ReportedFrom::Chat if is_group => SpamFlow::GroupInfoReport,
                ReportedFrom::Chat => SpamFlow::ContactInfo,
            },
            raw_message: original.proto,
            ..SpamReportRequest::default()
        };

        self.client.send_spam_report(request).await?;

        Ok(())
    }
}

// the message as it would be sent today, none when it was never stored or must not be shared
pub fn rebuild(original: &Original) -> Option<wa::Message> {
    if original.kind == Kind::Text && (original.is_edited || original.proto.is_none()) {
        // what is stored whole is still the first text
        return Some(wa::Message::text(original.text.clone()));
    }

    if matches!(original.kind, Kind::ViewOnce | Kind::Waiting) {
        return None;
    }

    let proto = original.proto.as_ref()?;

    wa::Message::decode_from_slice(proto).ok()
}

// the message that is answered, for the one that is sent
pub struct Answered {
    pub quote: Quote,
    pub context: wa::ContextInfo,
}

pub fn answer(
    store: &Store,
    chat: &str,
    id: &str,
    to: &Jid,
) -> Result<Answered, Problem> {
    let original = load_original(store, chat, id)?;
    let address = Address::read(&original.target)?;
    let text = quote_text(&original.text, original.kind);

    let sender = match address.sender {
        Some(sender) => sender.to_non_ad(),
        None => own_id(store)?,
    };

    // at least the words, when the message itself was not stored
    let quoted = rebuild(&original).unwrap_or_else(|| wa::Message::text(text.clone()));
    let context = build_quote_context_with_info(id, &sender, &address.chat, to, &quoted);

    Ok(Answered {
        quote: Quote {
            id: String::from(id),
            sender: original.target.sender,
            text,
        },
        context,
    })
}

// from the store, it is also known without a connection
fn own_id(store: &Store) -> Result<Jid, Problem> {
    let number = store
        .setting(OWN_NUMBER)?
        .ok_or("This device is not linked")?;

    Ok(Jid::pn(number))
}

// a plain text has no room for a context, so it becomes the longer kind
pub fn text_with_context(text: String, context: wa::ContextInfo) -> wa::Message {
    let mut extended = wa::message::ExtendedTextMessage::default();
    extended.text = Some(text);
    extended.context_info = MessageField::some(context);

    let mut message = wa::Message::default();
    message.extended_text_message = MessageField::some(extended);

    message
}

pub fn forwarded(original: &Original) -> Result<wa::Message, Problem> {
    let message = rebuild(original).ok_or("This message cannot be forwarded")?;

    Ok(message.prepare_for_forward())
}

// whoever was named in it before is still named
fn edited(original: &Original, text: &str) -> wa::Message {
    let mentioned = original.proto.as_deref().and_then(find_mentions).unwrap_or_default();

    if mentioned.people.is_empty() {
        return wa::Message::text(text);
    }

    let mut context = wa::ContextInfo::default();
    context.mentioned_jid = mentioned.people;

    let mut words = wa::message::ExtendedTextMessage::default();
    words.text = Some(String::from(text));
    words.context_info = MessageField::some(context);

    let mut message = wa::Message::default();
    message.extended_text_message = MessageField::some(words);

    message
}
