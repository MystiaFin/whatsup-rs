use whatsapp_rust::prelude::{ProtoMessage, wa};

use super::Shown;
use crate::store::{FileFacts, Kind, Media};

// a video, a sound or a document, none for anything else
pub fn read_file(message: &wa::Message) -> Option<Shown> {
    if let Some(video) = message.video_message.as_option() {
        let is_gif = video.gif_playback == Some(true);
        let kind = if is_gif { Kind::Gif } else { Kind::Video };

        return Some(read_video(video, kind));
    }

    if let Some(video) = message.ptv_message.as_option() {
        return Some(read_video(video, Kind::VideoNote));
    }

    if let Some(audio) = message.audio_message.as_option() {
        let is_voice = audio.ptt == Some(true);

        return Some(Shown {
            text: String::new(),
            kind: if is_voice { Kind::Voice } else { Kind::Audio },
            media: Some(Media {
                proto: audio.media_key.is_some().then(|| audio.encode_to_vec()),
                facts: FileFacts {
                    size: audio.file_length.and_then(|size| size.try_into().ok()),
                    seconds: audio.seconds,
                    ..FileFacts::default()
                },
                ..Media::default()
            }),
        });
    }

    let document = message.document_message.as_option()?;
    let name = document.file_name.clone().or_else(|| document.title.clone());

    Some(Shown {
        text: document.caption.clone().unwrap_or_default(),
        kind: Kind::Document,
        media: Some(Media {
            proto: document.media_key.is_some().then(|| document.encode_to_vec()),
            facts: FileFacts {
                name: name.filter(|name| !name.trim().is_empty()),
                size: document.file_length.and_then(|size| size.try_into().ok()),
                pages: document.page_count,
                ..FileFacts::default()
            },
            ..Media::default()
        }),
    })
}

fn read_video(video: &wa::message::VideoMessage, kind: Kind) -> Shown {
    Shown {
        text: video.caption.clone().unwrap_or_default(),
        kind,
        media: Some(Media {
            proto: video.media_key.is_some().then(|| video.encode_to_vec()),
            width: video.width,
            height: video.height,
            facts: FileFacts {
                size: video.file_length.and_then(|size| size.try_into().ok()),
                seconds: video.seconds,
                ..FileFacts::default()
            },
        }),
    }
}
