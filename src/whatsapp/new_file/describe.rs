use whatsapp_rust::prelude::{MessageField, wa};

use super::PreparedFile;
use crate::media::recording::Voice;
use crate::store::Kind;
use crate::whatsapp::media::PreparedImage;

type Context = MessageField<wa::ContextInfo>;

// the messages as they are sent, where the file is follows with the upload

pub fn photo(photo: &PreparedImage, caption: Option<String>, context: Context) -> wa::Message {
    let mut image = wa::message::ImageMessage::default();
    image.mimetype = Some(String::from("image/jpeg"));
    image.jpeg_thumbnail = Some(photo.thumbnail.clone());
    // without a size the receiving phone shows a square placeholder
    image.width = Some(photo.width);
    image.height = Some(photo.height);
    image.caption = caption;
    image.context_info = context;

    let mut message = wa::Message::default();
    message.image_message = MessageField::some(image);

    message
}

pub fn voice(voice: &Voice, context: Context) -> wa::Message {
    let mut audio = wa::message::AudioMessage::default();
    audio.mimetype = Some(String::from("audio/ogg; codecs=opus"));
    audio.ptt = Some(true);
    audio.seconds = Some(voice.seconds);
    audio.waveform = Some(voice.wave.clone());
    audio.file_length = Some(voice.file.len() as u64);
    audio.context_info = context;

    let mut message = wa::Message::default();
    message.audio_message = MessageField::some(audio);

    message
}

pub fn file(file: &PreparedFile, caption: Option<String>, context: Context) -> wa::Message {
    match file.kind {
        Kind::Video => video(file, caption, context),
        Kind::Audio => audio(file, context),
        _ => document(file, caption, context),
    }
}

fn video(file: &PreparedFile, caption: Option<String>, context: Context) -> wa::Message {
    let mut video = wa::message::VideoMessage::default();
    video.mimetype = Some(String::from(file.mimetype));
    video.seconds = file.seconds;
    video.file_length = Some(file.size);
    video.caption = caption;
    video.context_info = context;

    if let Some(still) = &file.still {
        video.jpeg_thumbnail = Some(still.thumbnail.clone());
        video.width = Some(still.size.0);
        video.height = Some(still.size.1);
    }

    let mut message = wa::Message::default();
    message.video_message = MessageField::some(video);

    message
}

fn audio(file: &PreparedFile, context: Context) -> wa::Message {
    let mut audio = wa::message::AudioMessage::default();
    audio.mimetype = Some(String::from(file.mimetype));
    audio.ptt = Some(false);
    audio.seconds = file.seconds;
    audio.file_length = Some(file.size);
    audio.context_info = context;

    let mut message = wa::Message::default();
    message.audio_message = MessageField::some(audio);

    message
}

fn document(file: &PreparedFile, caption: Option<String>, context: Context) -> wa::Message {
    let has_words = caption.is_some();

    let mut document = wa::message::DocumentMessage::default();
    document.mimetype = Some(String::from(file.mimetype));
    document.file_name = Some(file.name.clone());
    document.title = Some(file.name.clone());
    document.file_length = Some(file.size);
    document.caption = caption;
    document.context_info = context;

    let mut message = wa::Message::default();
    message.document_message = MessageField::some(document);

    if !has_words {
        return message;
    }

    // phones only show the words when the document is wrapped like this
    let mut wrapper = wa::message::FutureProofMessage::default();
    wrapper.message = MessageField::some(message);

    let mut wrapped = wa::Message::default();
    wrapped.document_with_caption_message = MessageField::some(wrapper);

    wrapped
}
