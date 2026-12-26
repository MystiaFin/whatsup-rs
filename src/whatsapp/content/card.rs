use whatsapp_rust::prelude::{MessageExt, ProtoMessage, wa};
use wa::message::ExtendedTextMessage;

use crate::store::{CardPicture, LinkCard, Media};

// the sender looked at the page behind a link and wrote down what it is. nothing is
// asked from that page here, it would learn who reads the message
pub fn find_card(base: &wa::Message) -> Option<Media> {
    let text = base.extended_text_message.as_option()?;

    if !has_words(text.title.as_deref()) {
        return None;
    }

    // the message has its text and what it answers already
    let mut card = text.clone();
    card.text = None;
    card.context_info = Default::default();

    Some(Media {
        proto: Some(card.encode_to_vec()),
        width: text.thumbnail_width,
        height: text.thumbnail_height,
        ..Media::default()
    })
}

pub fn read_card(proto: &[u8]) -> Option<LinkCard> {
    let card = ExtendedTextMessage::decode_from_slice(proto).ok()?;
    let picture = if has_large_picture(&card) {
        CardPicture::Large
    } else if card.jpeg_thumbnail.is_some() {
        CardPicture::Small
    } else {
        CardPicture::None
    };

    Some(LinkCard {
        title: card.title.filter(|title| has_words(Some(title.as_str())))?,
        description: card.description.unwrap_or_default(),
        picture,
    })
}

pub fn read_stored_card(proto: &[u8]) -> Option<Media> {
    let message = wa::Message::decode_from_slice(proto).ok()?;

    find_card(message.get_base_message())
}

pub fn has_large_picture(card: &ExtendedTextMessage) -> bool {
    card.thumbnail_direct_path.is_some()
        && card.media_key.is_some()
        && card.thumbnail_width.is_some_and(|width| width > 0)
        && card.thumbnail_height.is_some_and(|height| height > 0)
}

fn has_words(words: Option<&str>) -> bool {
    words.is_some_and(|words| !words.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(card: ExtendedTextMessage) -> wa::Message {
        let mut message = wa::Message::default();
        message.extended_text_message = whatsapp_rust::prelude::MessageField::some(card);

        message
    }

    #[test]
    fn a_card_needs_a_title() {
        let mut card = ExtendedTextMessage::default();
        card.text = Some("https://example.com".into());
        card.title = Some("Example".into());
        card.jpeg_thumbnail = Some(vec![1]);

        let found = find_card(&message(card.clone())).expect("it has a title");
        let read = read_card(&found.proto.unwrap()).unwrap();

        assert_eq!((read.title.as_str(), read.picture), ("Example", CardPicture::Small));

        card.title = Some(" ".into());

        assert!(find_card(&message(card)).is_none());
    }
}
