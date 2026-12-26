use std::fs;
use std::io;
use std::path::Path;

use crate::store::{OWN_NUMBER, Store};

// the same number keeps everything, the history then fills the gaps. returns whether it is
// another one. the media folder is a parameter for the tests
pub async fn link_number(
    store: &Store,
    number: &str,
    media_folder: &Path,
) -> rusqlite::Result<bool> {
    let known_number = store.setting(OWN_NUMBER)?;

    if known_number.as_deref() == Some(number) {
        return Ok(false);
    }

    // an unknown one is no reason to delete anything
    let is_other = known_number.is_some();

    if is_other {
        let _account = store.change_account().await;

        store.clear()?;

        // nothing leads to the files any more, so what is left only takes space
        if let Err(error) = empty_folder(media_folder) {
            log::error!("failed to remove the files of the other account: {error}");
        }
    }

    store.set_setting(OWN_NUMBER, number)?;

    Ok(is_other)
}

fn empty_folder(folder: &Path) -> io::Result<()> {
    fs::remove_dir_all(folder)?;
    fs::create_dir_all(folder)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::NewMessage;

    #[tokio::test]
    async fn only_another_number_starts_empty() {
        let folder = std::env::temp_dir().join(format!("whatsup-rs-link-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("failed to create the folder");
        let photo = folder.join("photo.jpg");
        fs::write(&photo, "photo").expect("failed to write");

        let store = Store::open(Path::new(":memory:")).expect("failed to open store");
        let message = NewMessage {
            chat: "1@s.whatsapp.net".into(),
            id: "A".into(),
            ..NewMessage::default()
        };
        store.add_message(&message).expect("failed to add");

        // the first two are an unknown number and then the same one
        for (number, is_other) in [("49", false), ("49", false), ("62", true)] {
            let result = link_number(&store, number, &folder).await;
            assert_eq!(result.expect("failed to link"), is_other);

            let count = store.chats().expect("failed to read").len();
            assert_eq!(count == 0, is_other);
            assert_eq!(photo.exists(), !is_other);
        }

        assert!(folder.exists());
        fs::remove_dir_all(folder).expect("failed to clean up");
    }
}
