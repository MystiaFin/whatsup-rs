use std::path::{Path, PathBuf};

use iced::Task;

use super::{App, Message};
use crate::store::{self, Kind};

// what only shows something. anything else could be a program, strangers send files too
const HARMLESS: [&str; 34] = [
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "rtf", "txt", "csv",
    "epub", "jpg", "jpeg", "png", "gif", "webp", "heic", "mp4", "mov", "3gp", "mkv", "webm", "mp3",
    "m4a", "aac", "amr", "ogg", "opus", "wav", "flac", "zip",
];

impl App {
    // in the program that the system has for it. the id is that of a message in the open chat
    pub(super) fn open_file(&self, id: &str) -> Task<Message> {
        let Some(load) = self.load_named_file(id) else {
            return Task::none();
        };

        Task::future(async move {
            let (path, name) = match load.await {
                Ok(file) => file,
                Err(failure) => return failure,
            };

            if !is_harmless(&path) {
                return Message::SaveCopy(path, name);
            }

            // finding the program can take a moment
            let result = tokio::task::spawn_blocking(|| open::that_detached(path)).await;

            match result {
                Ok(Ok(())) => return Message::Nothing,
                Ok(Err(error)) => log::warn!("failed to open a file: {error}"),
                Err(error) => log::warn!("failed to open a file: {error}"),
            }

            Message::Toast(String::from("The file could not be opened"))
        })
    }

    pub(super) fn save_as(&self, id: &str) -> Task<Message> {
        let Some(load) = self.load_named_file(id) else {
            return Task::none();
        };

        Task::future(async move {
            match load.await {
                Ok((path, name)) => Message::SaveCopy(path, name),
                Err(failure) => failure,
            }
        })
    }

    // where the file is and what it is called, or what to tell when it cannot be loaded
    fn load_named_file(
        &self,
        id: &str,
    ) -> Option<impl Future<Output = Result<(PathBuf, String), Message>> + use<>> {
        let request = self.media_request(id, true)?;
        // it can be older than the messages that are loaded
        let message = self.store.message(&request.chat, id).ok()??;
        let name = message.facts.name;

        Some(async move {
            let path = request.load_file().await.map_err(|problem| {
                log::warn!("failed to load a file: {problem:?}");

                Message::Toast(String::from("Could not load the file"))
            })?;
            let name = name_to_save(&path, name.as_deref());

            Ok((path, name))
        })
    }
}

// only documents have a name of their own
pub fn title(message: &store::Message) -> &str {
    let usual = match message.kind {
        Kind::Voice => "Voice message",
        Kind::Audio => "Audio",
        _ => "Document",
    };

    message.facts.name.as_deref().unwrap_or(usual)
}

fn is_harmless(path: &Path) -> bool {
    let extension = path.extension().and_then(|extension| extension.to_str());

    extension.is_some_and(|extension| HARMLESS.contains(&extension))
}

// the sender chose the name, it must stay a name and look like what it is
fn name_to_save(path: &Path, name: Option<&str>) -> String {
    let own_name = path.file_name().unwrap_or_default().to_string_lossy();

    let safe_name: String = name
        .unwrap_or_default()
        .chars()
        .filter(|letter| !letter.is_control() && !turns_direction(*letter))
        .map(|letter| if r#"/\:*?"<>|"#.contains(letter) { '_' } else { letter })
        .collect();
    let safe_name = safe_name.trim().trim_start_matches('.');

    if safe_name.is_empty() {
        return own_name.into_owned();
    }

    String::from(safe_name)
}

// with these a name can hide its real ending
fn turns_direction(letter: char) -> bool {
    matches!(letter, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_from_a_stranger_stays_a_name() {
        let path = Path::new("/media/1-A.pdf");

        assert_eq!(name_to_save(path, Some("Plan.pdf")), "Plan.pdf");
        assert_eq!(name_to_save(path, Some("../../.bashrc")), "_.._.bashrc");
        assert_eq!(name_to_save(path, Some("a\u{202e}fdp.exe")), "afdp.exe");
        assert_eq!(name_to_save(path, Some(" ")), "1-A.pdf");
        assert_eq!(name_to_save(path, None), "1-A.pdf");
    }

    #[test]
    fn programs_are_not_opened() {
        assert!(is_harmless(Path::new("a.pdf")));

        for name in ["a.exe", "a.desktop", "a.sh", "a.html", "a.bin", "a"] {
            assert!(!is_harmless(Path::new(name)), "{name}");
        }
    }
}
