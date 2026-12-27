use whatsapp_rust::prelude::{MessageBuilderExt, MessageField, wa};

use wa::message::call_log_message::CallOutcome;
use wa::message::protocol_message::Type as ProtocolType;

use crate::store::{Kind, Quote};

use super::*;

const ANA: &str = "1@s.whatsapp.net";

fn key(id: &str) -> MessageField<wa::MessageKey> {
    let mut key = wa::MessageKey::default();
    key.id = Some(id.into());

    MessageField::some(key)
}

fn protocol(kind: ProtocolType) -> wa::message::ProtocolMessage {
    let mut protocol = wa::message::ProtocolMessage::default();
    protocol.key = key("A");
    protocol.r#type = Some(kind);

    protocol
}

// a message with one field filled in
fn build(fill: impl FnOnce(&mut wa::Message)) -> wa::Message {
    let mut message = wa::Message::default();
    fill(&mut message);

    message
}

fn wrap_protocol(protocol: wa::message::ProtocolMessage) -> wa::Message {
    build(|message| message.protocol_message = MessageField::some(protocol))
}

fn expect_shown(message: &wa::Message) -> Shown {
    match read(message) {
        Content::Show(shown) => shown,
        other => panic!("expected a bubble, got {other:?}"),
    }
}

#[test]
fn reads_text() {
    assert_eq!(read(&wa::Message::text("halo")), show_text("halo"));
}

#[test]
fn reads_a_photo_with_its_caption() {
    let mut photo = wa::message::ImageMessage::default();
    photo.caption = Some("cat".into());
    photo.media_key = Some(vec![1]);

    let shown = expect_shown(&build(|message| {
        message.image_message = MessageField::some(photo);
    }));

    assert_eq!(shown.text, "cat");
    assert_eq!(shown.kind, Kind::Photo);
    assert!(shown.media.expect("a photo has a file").proto.is_some());
}

#[test]
fn reads_both_kinds_of_sticker() {
    let mut sticker = wa::message::StickerMessage::default();
    sticker.width = Some(512);
    sticker.height = Some(512);
    let normal = build(|message| message.sticker_message = MessageField::some(sticker));

    let mut wrapper = wa::message::FutureProofMessage::default();
    wrapper.message = MessageField::some(normal.clone());
    let lottie = build(|message| message.lottie_sticker_message = MessageField::some(wrapper));

    for (message, expected_kind) in [(normal, Kind::Sticker), (lottie, Kind::LottieSticker)] {
        let shown = expect_shown(&message);
        let media = shown.media.expect("a sticker has a file");

        assert_eq!(shown.text, "");
        assert_eq!(shown.kind, expected_kind);
        assert!(media.proto.is_some());
        assert_eq!((media.width, media.height), (Some(512), Some(512)));
    }
}

#[test]
fn preview_names_files_without_a_caption() {
    assert_eq!(preview("one\ntwo", Kind::Text), "one");
    assert_eq!(preview("", Kind::Photo), "Photo");
    assert_eq!(preview("cat", Kind::Photo), "cat");
    assert_eq!(preview("[sticker]", Kind::Sticker), "Sticker");
}

#[test]
fn reads_delete_and_edit() {
    let delete = wrap_protocol(protocol(ProtocolType::REVOKE));
    assert_eq!(read(&delete), Content::Delete { id: "A".into() });

    let mut edit = protocol(ProtocolType::MESSAGE_EDIT);
    edit.edited_message = MessageField::some(wa::Message::text("fixed"));
    let expected = Content::Edit {
        id: "A".into(),
        text: "fixed".into(),
    };
    assert_eq!(read(&wrap_protocol(edit)), expected);
}

#[test]
fn reads_a_video_message() {
    let message = build(|message| {
        message.ptv_message = MessageField::some(wa::message::VideoMessage::default());
    });

    let Content::Show(shown) = read(&message) else {
        panic!("it is shown");
    };
    assert_eq!(shown.kind, Kind::VideoNote);
}

#[test]
fn describes_a_poll_with_its_options() {
    let mut poll = wa::message::PollCreationMessage::default();
    poll.name = Some("When?".into());

    for name in ["Today", "Later"] {
        let mut option = wa::message::poll_creation_message::Option::default();
        option.option_name = Some(name.into());
        poll.options.push(option);
    }

    let message = build(|message| message.poll_creation_message_v3 = MessageField::some(poll));

    assert_eq!(read(&message), show_text("Poll: When?\n• Today\n• Later"));
}

#[test]
fn describes_several_contacts() {
    let mut list = wa::message::ContactsArrayMessage::default();

    for name in ["Ana", "Bima"] {
        let mut contact = wa::message::ContactMessage::default();
        contact.display_name = Some(name.into());
        list.contacts.push(contact);
    }

    let message = build(|message| message.contacts_array_message = MessageField::some(list));

    assert_eq!(read(&message), show_text("[contacts: Ana, Bima]"));
}

#[test]
fn describes_business_messages_with_their_buttons() {
    let mut button_text = wa::message::buttons_message::button::ButtonText::default();
    button_text.display_text = Some("Track".into());
    let mut button = wa::message::buttons_message::Button::default();
    button.button_text = MessageField::some(button_text);

    let mut business = wa::message::ButtonsMessage::default();
    business.content_text = Some("Your order is here".into());
    business.footer_text = Some("The shop".into());
    business.buttons.push(button);

    let message = build(|message| message.buttons_message = MessageField::some(business));

    let expected = show_text("Your order is here\nThe shop\n[Track]");
    assert_eq!(read(&message), expected);
}

#[test]
fn describes_a_missed_call() {
    let mut call = wa::message::CallLogMessage::default();
    call.call_outcome = Some(CallOutcome::MISSED);

    let message = build(|message| message.call_log_messsage = MessageField::some(call));

    let Content::Show(shown) = read(&message) else {
        panic!("it is shown");
    };
    assert_eq!((shown.text.as_str(), shown.kind), ("Missed voice call", Kind::Call));
}

#[test]
fn a_kind_without_words_points_to_the_phone() {
    let invoice = build(|message| {
        message.invoice_message = MessageField::some(wa::message::InvoiceMessage::default());
    });
    let newer_than_the_library = build(|message| {
        message.message_context_info = MessageField::some(wa::MessageContextInfo::default());
    });

    for message in [invoice, newer_than_the_library] {
        assert_eq!(read(&message), show_kind(Kind::Unsupported));
    }
}

#[test]
fn background_messages_stay_silent() {
    let vote = build(|message| {
        message.poll_update_message = MessageField::some(wa::message::PollUpdateMessage::default());
    });
    let keys = build(|message| {
        message.sender_key_distribution_message =
            MessageField::some(wa::message::SenderKeyDistributionMessage::default());
        message.message_context_info = MessageField::some(wa::MessageContextInfo::default());
    });

    for message in [wa::Message::default(), vote, keys] {
        assert_eq!(read(&message), Content::Nothing);
    }
}

#[test]
fn nothing_of_a_view_once_photo_is_kept() {
    let mut photo = wa::message::ImageMessage::default();
    photo.media_key = Some(vec![1; 32]);
    photo.caption = Some("secret".into());

    let inner = build(|message| message.image_message = MessageField::some(photo.clone()));
    let mut wrapper = wa::message::FutureProofMessage::default();
    wrapper.message = MessageField::some(inner);
    let wrapped = build(|message| message.view_once_message_v2 = MessageField::some(wrapper));

    photo.view_once = Some(true);
    let flagged = build(|message| message.image_message = MessageField::some(photo));

    for message in [wrapped, flagged] {
        let stored = to_store(&message, expect_shown(&message), 10);

        assert_eq!(stored.kind, Kind::ViewOnce);
        assert_eq!(stored.text, "");
        assert_eq!(stored.media, None);
        assert_eq!(stored.proto, None);
    }
}

#[test]
fn reads_a_reaction() {
    let mut reaction = wa::message::ReactionMessage::default();
    reaction.key = key("A");
    reaction.text = Some("👍".into());

    let message = build(|message| message.reaction_message = MessageField::some(reaction));
    let expected = Content::React {
        id: "A".into(),
        emoji: "👍".into(),
    };

    assert_eq!(read(&message), expected);
}

#[test]
fn a_pin_without_a_duration_stays_a_week() {
    let mut pin = wa::message::PinInChatMessage::default();
    pin.key = key("A");
    pin.r#type = Some(wa::message::pin_in_chat_message::Type::PIN_FOR_ALL);

    let message = build(|message| message.pin_in_chat_message = MessageField::some(pin));
    let expected = Content::Pin {
        id: "A".into(),
        duration_seconds: Some(USUAL_PIN_SECONDS),
    };

    assert_eq!(read(&message), expected);
}

#[test]
fn reads_the_timer_of_a_chat() {
    let mut change = wa::message::ProtocolMessage::default();
    change.r#type = Some(ProtocolType::EPHEMERAL_SETTING);
    change.ephemeral_expiration = Some(86_400);

    let expected = Content::Timer(Timer {
        seconds: 86_400,
        set_at: None,
    });

    assert_eq!(read(&wrap_protocol(change)), expected);
}

#[test]
fn reads_what_belongs_to_a_reply() {
    let mut context = wa::ContextInfo::default();
    context.stanza_id = Some("first message".into());
    context.participant = Some("1:5@s.whatsapp.net".into());
    context.quoted_message = MessageField::some(wa::Message::text("first"));
    context.expiration = Some(60);

    let mut words = wa::message::ExtendedTextMessage::default();
    words.text = Some("second".into());
    words.context_info = MessageField::some(context);

    let message = build(|message| message.extended_text_message = MessageField::some(words));
    let stored = to_store(&message, expect_shown(&message), 100);

    assert_eq!(stored.text, "second");
    assert_eq!(stored.expires_at, Some(160));
    assert_eq!(
        stored.quote,
        Some(Quote {
            id: "first message".into(),
            sender: ANA.into(),
            text: "first".into(),
        })
    );
    assert!(mentions_any(&message, &[ANA.into()]));
    assert!(!mentions_any(&message, &["2@s.whatsapp.net".into()]));
}

#[test]
fn times_end_up_in_seconds() {
    assert_eq!(to_seconds(1_800_000_000), 1_800_000_000);
    assert_eq!(to_seconds(1_800_000_000_000), 1_800_000_000);
}
