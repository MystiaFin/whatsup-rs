use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::Task;
use rfd::{AsyncFileDialog, FileHandle};

use super::{DraftMessage, Message};

// nobody closes a window that fast, so it never opened
const FASTEST_PERSON: Duration = Duration::from_millis(250);

pub fn pick_image(chat: String) -> Task<Message> {
    let window = AsyncFileDialog::new()
        .add_filter("Images", &["jpg", "jpeg", "png", "webp"])
        .pick_file();

    Task::future(async move {
        match wait_for_choice(window).await {
            Ok(Some(path)) => Message::Draft(DraftMessage::ImagePicked { chat, path }),
            Ok(None) => Message::Nothing,
            Err(problem) => Message::Toast(problem),
        }
    })
}

pub fn save_copy(source: PathBuf) -> Task<Message> {
    let mut window = AsyncFileDialog::new();

    if let Some(name) = source.file_name() {
        window = window.set_file_name(name.to_string_lossy());
    }

    let window = window.save_file();

    Task::future(async move {
        let target = match wait_for_choice(window).await {
            Ok(Some(path)) => path,
            Ok(None) => return Message::Nothing,
            Err(problem) => return Message::Toast(problem),
        };

        Message::Toast(match tokio::fs::copy(source, target).await {
            Ok(_) => String::from("Photo saved"),
            Err(error) => {
                log::warn!("failed to save a copy of a photo: {error}");

                String::from("Could not save the photo")
            }
        })
    })
}

// rfd answers the same for a closed window and for one that could not open, it only logs why
async fn wait_for_choice(
    window: impl Future<Output = Option<FileHandle>>,
) -> Result<Option<PathBuf>, String> {
    let asked_at = Instant::now();
    let choice = window.await;

    if choice.is_none() && asked_at.elapsed() < FASTEST_PERSON {
        return Err(String::from("The window for choosing a file could not be opened"));
    }

    Ok(choice.map(|file| file.path().to_path_buf()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_answer_at_once_means_that_no_window_opened() {
        assert!(wait_for_choice(async { None }).await.is_err());

        let closed = async {
            tokio::time::sleep(FASTEST_PERSON).await;

            None
        };
        assert_eq!(wait_for_choice(closed).await, Ok(None));
    }
}
