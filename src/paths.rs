use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

fn data_dir() -> PathBuf {
    // tests must never touch the real chats
    if cfg!(test) {
        return std::env::temp_dir().join("whatsup-rs-test-data");
    }

    let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));

    base.join("whatsup-rs")
}

/// Keys and login of the linked device.
pub fn session_file() -> PathBuf {
    data_dir().join("session.db")
}

/// Chats and messages shown in the UI.
pub fn chats_file() -> PathBuf {
    data_dir().join("chats.db")
}

pub fn media_dir() -> PathBuf {
    data_dir().join("media")
}

pub fn create_data_dirs() -> io::Result<()> {
    fs::create_dir_all(media_dir())?;

    // messages and login keys sit here unencrypted, keep other users out
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        fs::set_permissions(data_dir(), fs::Permissions::from_mode(0o700))?;
    }

    Ok(())
}

/// Returns None when another instance holds the lock.
pub fn lock_instance() -> Option<File> {
    let file = File::create(data_dir().join("lock")).ok()?;

    file.try_lock().ok()?;

    Some(file)
}

/// The message id comes from the sender, so only letters and digits are kept.
pub fn media_file(chat: &str, message_id: &str, extension: &str) -> PathBuf {
    let chat = keep_letters_and_digits(chat);
    let message_id = keep_letters_and_digits(message_id);

    media_dir().join(format!("{chat}-{message_id}.{extension}"))
}

// where a file grows until it is complete. a document can itself end with "part"
pub fn unfinished(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".part");

    PathBuf::from(name)
}

// what was left behind when the app ended in the middle of something
pub fn remove_unfinished() -> io::Result<()> {
    for entry in fs::read_dir(media_dir())? {
        let path = entry?.path();

        if is_unfinished(&path) {
            fs::remove_file(path)?;
        }
    }

    Ok(())
}

// these have two endings, the names of whole files have one
fn is_unfinished(path: &Path) -> bool {
    let is_part = path.extension().is_some_and(|ending| ending == "part");

    is_part && Path::new(path.file_stem().unwrap_or_default()).extension().is_some()
}

fn keep_letters_and_digits(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphanumeric)
        .take(80)
        .collect()
}

// forgets the linked device, not what it brought
pub fn remove_session() -> io::Result<()> {
    for name in ["session.db", "session.db-wal", "session.db-shm"] {
        let result = fs::remove_file(data_dir().join(name));

        if let Err(error) = result
            && error.kind() != io::ErrorKind::NotFound
        {
            return Err(error);
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_file_cannot_leave_the_media_folder() {
        let path = media_file("1@s.whatsapp.net", "../../../.bashrc", "jpg");

        assert_eq!(path, media_dir().join("1swhatsappnet-bashrc.jpg"));
    }
    #[test]
    fn an_unfinished_file_never_has_the_final_name() {
        let path = media_file("1@s.whatsapp.net", "A", "part");

        assert_eq!(unfinished(&path), media_dir().join("1swhatsappnet-A.part.part"));
        assert!(is_unfinished(&unfinished(&path)));
        assert!(!is_unfinished(&path));
    }
}
