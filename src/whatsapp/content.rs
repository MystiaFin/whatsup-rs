use whatsapp_rust::prelude::{MessageExt, ProtoMessage, wa};

use crate::store::{Kind, Media};

/// What a WhatsApp message means for the chat view.
#[derive(Debug, PartialEq)]
pub enum Content {
    Show {
        text: String,
        media: Option<Media>,
    },
    Edit {
        id: String,
        text: String,
    },
    Delete {
        id: String,
    },
    /// reactions, key exchanges and other things without a bubble
    Nothing,
}

pub fn read(message: &wa::Message) -> Content {
    let base = message.get_base_message();

    if let Some(protocol) = base.protocol_message.as_option() {
        return read_protocol(protocol);
    }

    if let Some(text) = message.text_content() {
        return show(text);
    }

    if let Some(image) = base.image_message.as_option() {
        return Content::Show {
            text: image.caption.clone().unwrap_or_default(),
            media: Some(Media {
                kind: Kind::Photo,
                proto: Some(image.encode_to_vec()),
                width: image.width,
                height: image.height,
            }),
        };
    }

    match describe(base) {
        Some(text) => show(&text),
        None => Content::Nothing,
    }
}

fn show(text: &str) -> Content {
    Content::Show {
        text: text.to_string(),
        media: None,
    }
}

fn read_protocol(protocol: &wa::message::ProtocolMessage) -> Content {
    use wa::message::protocol_message::Type;

    let target = protocol.key.as_option().and_then(|key| key.id.clone());

    let Some(id) = target else {
        return Content::Nothing;
    };

    if protocol.r#type == Some(Type::REVOKE.into()) {
        return Content::Delete { id };
    }

    let Some(edited) = protocol.edited_message.as_option() else {
        return Content::Nothing;
    };

    let new_text = edited.text_content().or_else(|| edited.get_caption());

    match new_text {
        Some(text) => Content::Edit {
            id,
            text: text.to_string(),
        },
        None => Content::Nothing,
    }
}

/// Stand-in text for kinds the app cannot show yet.
fn describe(message: &wa::Message) -> Option<String> {
    if let Some(video) = message.video_message.as_option() {
        return Some(with_caption("[video]", video.caption.as_deref()));
    }

    if let Some(document) = message.document_message.as_option() {
        let name = document.file_name.as_deref().unwrap_or("unnamed");
        let label = format!("[document: {name}]");

        return Some(with_caption(&label, document.caption.as_deref()));
    }

    if let Some(audio) = message.audio_message.as_option() {
        let is_voice_note = audio.ptt == Some(true);
        let label = if is_voice_note {
            "[voice message]"
        } else {
            "[audio]"
        };

        return Some(label.to_string());
    }

    if message.sticker_message.as_option().is_some() {
        return Some("[sticker]".to_string());
    }

    if message.location_message.as_option().is_some() {
        return Some("[location]".to_string());
    }

    if message.contact_message.as_option().is_some() {
        return Some("[contact]".to_string());
    }

    None
}

fn with_caption(label: &str, caption: Option<&str>) -> String {
    match caption {
        Some(caption) if !caption.is_empty() => format!("{label} {caption}"),
        _ => label.to_string(),
    }
}

/// One line for the chat list and notifications.
pub fn preview(text: &str, has_image: bool) -> String {
    let first_line = text.lines().next().unwrap_or_default();

    if has_image {
        return with_caption("[photo]", Some(first_line));
    }

    first_line.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use whatsapp_rust::prelude::{MessageBuilderExt, MessageField};

    fn protocol(kind: wa::message::protocol_message::Type) -> wa::message::ProtocolMessage {
        let mut key = wa::MessageKey::default();
        key.id = Some("A".into());

        let mut protocol = wa::message::ProtocolMessage::default();
        protocol.key = MessageField::some(key);
        protocol.r#type = Some(kind.into());
        protocol
    }

    fn wrap(protocol: wa::message::ProtocolMessage) -> wa::Message {
        let mut message = wa::Message::default();
        message.protocol_message = MessageField::some(protocol);
        message
    }

    #[test]
    fn reads_text() {
        let content = read(&wa::Message::text("halo"));

        assert_eq!(content, show("halo"));
    }

    #[test]
    fn reads_image_with_caption() {
        let mut image = wa::message::ImageMessage::default();
        image.caption = Some("cat".into());
        let mut message = wa::Message::default();
        message.image_message = MessageField::some(image);

        let Content::Show { text, media } = read(&message) else {
            panic!("expected an image");
        };
        assert_eq!(text, "cat");
        assert_eq!(media.unwrap().kind, Kind::Photo);
    }

    #[test]
    fn reads_delete_and_edit() {
        use wa::message::protocol_message::Type;

        let delete = wrap(protocol(Type::REVOKE));
        assert_eq!(read(&delete), Content::Delete { id: "A".into() });

        let mut edit = protocol(Type::MESSAGE_EDIT);
        edit.edited_message = MessageField::some(wa::Message::text("fixed"));
        let expected = Content::Edit {
            id: "A".into(),
            text: "fixed".into(),
        };
        assert_eq!(read(&wrap(edit)), expected);
    }

    #[test]
    fn ignores_unknown_messages() {
        assert_eq!(read(&wa::Message::default()), Content::Nothing);
    }
}
