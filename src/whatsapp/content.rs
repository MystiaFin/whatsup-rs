use whatsapp_rust::prelude::{MessageExt, ProtoMessage, wa};

use crate::store::{Kind, Media};

/// What a WhatsApp message means for the chat view.
#[derive(Debug, PartialEq)]
pub enum Content {
    Show(Shown),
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

#[derive(Debug, Default, PartialEq)]
pub struct Shown {
    pub text: String,
    pub kind: Kind,
    // none when there is no file
    pub media: Option<Media>,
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
        return Content::Show(Shown {
            text: image.caption.clone().unwrap_or_default(),
            kind: Kind::Photo,
            media: Some(Media {
                proto: Some(image.encode_to_vec()),
                width: image.width,
                height: image.height,
            }),
        });
    }

    if let Some(sticker) = base.sticker_message.as_option() {
        let is_wrapped = message.lottie_sticker_message.as_option().is_some();
        let is_lottie = is_wrapped || sticker.is_lottie == Some(true);
        let kind = if is_lottie {
            Kind::LottieSticker
        } else {
            Kind::Sticker
        };

        return Content::Show(Shown {
            text: String::new(),
            kind,
            media: Some(Media {
                proto: Some(sticker.encode_to_vec()),
                width: sticker.width,
                height: sticker.height,
            }),
        });
    }

    match describe(base) {
        Some(text) => show(&text),
        None => Content::Nothing,
    }
}

fn show(text: &str) -> Content {
    Content::Show(Shown {
        text: text.to_string(),
        ..Shown::default()
    })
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
pub fn preview(text: &str, kind: Kind) -> &str {
    let first_line = text.lines().next().unwrap_or_default();

    match kind {
        // stickers from before the keys were stored still have a label as text
        Kind::Sticker | Kind::LottieSticker => "Sticker",
        Kind::Photo if first_line.is_empty() => "Photo",
        Kind::Photo | Kind::Text => first_line,
    }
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

        let Content::Show(shown) = read(&message) else {
            panic!("expected an image");
        };
        assert_eq!(shown.text, "cat");
        assert_eq!(shown.kind, Kind::Photo);
    }

    #[test]
    fn reads_both_kinds_of_sticker() {
        let mut sticker = wa::message::StickerMessage::default();
        sticker.width = Some(512);
        sticker.height = Some(512);
        let mut normal = wa::Message::default();
        normal.sticker_message = MessageField::some(sticker);

        let mut wrapper = wa::message::FutureProofMessage::default();
        wrapper.message = MessageField::some(normal.clone());
        let mut lottie = wa::Message::default();
        lottie.lottie_sticker_message = MessageField::some(wrapper);

        for (message, expected) in [(normal, Kind::Sticker), (lottie, Kind::LottieSticker)] {
            let Content::Show(shown) = read(&message) else {
                panic!("expected a sticker");
            };
            let media = shown.media.unwrap();

            assert_eq!(shown.text, "");
            assert_eq!(shown.kind, expected);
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
