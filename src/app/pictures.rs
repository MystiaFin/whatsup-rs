use std::sync::Arc;

use iced::Task;
use iced::widget::image::Handle;
use iced::widget::text_editor;
use tokio::sync::Semaphore;

use super::{App, Draft, Message, Purpose, file_window};
use crate::picture;
use crate::whatsapp::{self, FileToSend, PictureSource, Prepared, PreparedFile};

pub const CAPTION: &str = "caption";

const MOST_PICTURES: usize = 30;
// what is shown, the picture that is sent can be larger
const SHOWN_SIDE: u32 = 1200;
const SMALL_SIDE: u32 = 104;

// each of them is unpacked in memory for a moment
static WORKERS: Semaphore = Semaphore::const_new(2);

// the pictures that are about to be sent. nothing leaves before "send" is pressed
#[derive(Default)]
pub struct PicturePage {
    pub pictures: Vec<NewPicture>,
    // the place of the one that is shown large
    pub shown: usize,
}

pub struct NewPicture {
    number: u64,
    pub caption: text_editor::Content,
    // none while it is being prepared
    pub ready: Option<ReadyPicture>,
}

#[derive(Debug, Clone)]
pub struct ReadyPicture {
    prepared: Arc<Prepared>,
    // none for a sound and a document
    pub shown: Option<ShownPicture>,
}

#[derive(Debug, Clone)]
pub struct ShownPicture {
    pub large: Handle,
    pub small: Handle,
}

impl ReadyPicture {
    // none for a photo
    pub fn file(&self) -> Option<&PreparedFile> {
        match &*self.prepared {
            Prepared::File(file) => Some(file),
            Prepared::Photo(_) => None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum PicturesMessage {
    Choose,
    // for the chat that was open when the window for choosing opened
    Add(String, Vec<PictureSource>),
    // the number of a picture
    Prepared(u64, Result<ReadyPicture, String>),
    Show(usize),
    Remove(usize),
    Type(text_editor::Action),
    Send,
    Close,
}

impl PicturePage {
    pub fn shown_picture(&self) -> Option<&NewPicture> {
        self.pictures.get(self.shown)
    }

    pub fn is_ready(&self) -> bool {
        self.pictures.iter().all(|picture| picture.ready.is_some())
    }

    fn remove(&mut self, place: usize) {
        if place >= self.pictures.len() {
            return;
        }

        self.pictures.remove(place);

        // the one that is shown stays the same, or the next one takes its place
        if place < self.shown || self.shown == self.pictures.len() {
            self.shown = self.shown.saturating_sub(1);
        }
    }
}

impl App {
    // none while no pictures are about to be sent
    pub fn picture_page(&self) -> Option<&PicturePage> {
        self.draft()?.pictures.as_ref()
    }

    pub(super) fn update_pictures(&mut self, message: PicturesMessage) -> Task<Message> {
        match message {
            PicturesMessage::Choose => return self.choose_pictures(),
            PicturesMessage::Add(chat, sources) => return self.add_pictures(chat, sources),
            PicturesMessage::Send => return self.send_pictures(),
            PicturesMessage::Close => {
                self.close_pictures();
            }
            PicturesMessage::Prepared(number, result) => self.finish_picture(number, result),
            PicturesMessage::Show(place) => {
                if let Some(page) = self.picture_page_mut() {
                    page.shown = place;
                }
            }
            PicturesMessage::Remove(place) => {
                if let Some(page) = self.picture_page_mut() {
                    page.remove(place);
                }

                self.close_empty_page();
            }
            PicturesMessage::Type(action) => {
                if let Some(page) = self.picture_page_mut()
                    && let Some(picture) = page.pictures.get_mut(page.shown)
                {
                    picture.caption.perform(action);
                }
            }
        }

        Task::none()
    }

    fn picture_page_mut(&mut self) -> Option<&mut PicturePage> {
        self.draft_mut()?.pictures.as_mut()
    }

    // returns false when there was no page
    pub(super) fn close_pictures(&mut self) -> bool {
        self.draft_mut()
            .is_some_and(|draft| draft.pictures.take().is_some())
    }

    fn close_empty_page(&mut self) {
        if self.picture_page().is_some_and(|page| page.pictures.is_empty()) {
            self.close_pictures();
        }
    }

    fn choose_pictures(&self) -> Task<Message> {
        let Some(chat) = self.open_chat.as_ref().map(|chat| chat.id.clone()) else {
            return Task::none();
        };

        file_window::pick_files(move |paths| {
            let sources = paths.into_iter().map(PictureSource::File).collect();

            Message::Pictures(PicturesMessage::Add(chat, sources))
        })
    }

    pub(super) fn add_pictures(
        &mut self,
        chat: String,
        mut sources: Vec<PictureSource>,
    ) -> Task<Message> {
        // the window for choosing can stay open while another chat is opened
        let chat = self.store.resolve(&chat).unwrap_or(chat);
        let is_open = self.open_chat.as_ref().is_some_and(|open| open.id == chat);
        let opened = if is_open {
            Task::none()
        } else {
            self.open(chat.clone())
        };
        self.layer = None;
        self.viewer = None;

        let Some(draft) = self.drafts.get_mut(&chat) else {
            return opened;
        };

        let page = draft.pictures.get_or_insert_default();
        let room = MOST_PICTURES.saturating_sub(page.pictures.len());
        let are_too_many = sources.len() > room;
        sources.truncate(room);

        if !sources.is_empty() {
            page.shown = page.pictures.len();
        }

        let mut tasks = Vec::new();

        for source in sources {
            self.picture_count += 1;

            let number = self.picture_count;

            page.pictures.push(NewPicture {
                number,
                caption: text_editor::Content::new(),
                ready: None,
            });
            tasks.push(Task::perform(prepare(source), move |result| {
                Message::Pictures(PicturesMessage::Prepared(number, result))
            }));
        }

        if are_too_many {
            self.show_toast(format!("Only {MOST_PICTURES} files can be sent at once"));
        }

        self.close_empty_page();
        tasks.push(opened.chain(self.focus_typing_place()));

        Task::batch(tasks)
    }

    fn finish_picture(&mut self, number: u64, result: Result<ReadyPicture, String>) {
        let is_wanted = |picture: &NewPicture| picture.number == number;
        let has_it = |draft: &&mut Draft| {
            let page = draft.pictures.as_ref();

            page.is_some_and(|page| page.pictures.iter().any(is_wanted))
        };

        // another chat can be open by now, and the page can be closed
        let Some(draft) = self.drafts.values_mut().find(has_it) else {
            return;
        };

        let Some(page) = &mut draft.pictures else {
            return;
        };

        let Some(place) = page.pictures.iter().position(is_wanted) else {
            return;
        };

        match result {
            Ok(ready) => page.pictures[place].ready = Some(ready),
            Err(error) => {
                page.remove(place);

                if page.pictures.is_empty() {
                    draft.pictures = None;
                }

                self.show_failure("This file could not be added", error);
            }
        }
    }

    // everything is stored before this returns, so nothing written later can overtake it
    // and nothing is lost when the app is closed
    fn send_pictures(&mut self) -> Task<Message> {
        let Some(chat_id) = self.open_chat.as_ref().map(|chat| chat.id.clone()) else {
            return Task::none();
        };

        let Some(draft) = self.drafts.get_mut(&chat_id) else {
            return Task::none();
        };

        if !draft.pictures.as_ref().is_some_and(PicturePage::is_ready) {
            return Task::none();
        }

        let mut failure = None;

        while let Some(page) = &draft.pictures
            && let Some(picture) = page.pictures.first()
            && let Some(ready) = &picture.ready
        {
            let outgoing = FileToSend {
                chat: chat_id.clone(),
                file: ready.prepared.clone(),
                caption: String::from(picture.caption.text().trim()),
                answers: draft.answered_place(),
            };

            if let Err(error) = whatsapp::write_file(&self.store, outgoing) {
                failure = Some(error);
                break;
            }

            if let Some(page) = &mut draft.pictures {
                page.remove(0);
            }

            // only the first one is the answer
            if matches!(draft.purpose, Purpose::Answer(_)) {
                draft.purpose = Purpose::NewMessage;
            }
        }

        self.close_empty_page();

        if let Some(error) = failure {
            self.show_failure("The file could not be sent", error);
        }

        Task::batch([self.show_newest(), self.send_next(chat_id)])
    }
}

async fn prepare(source: PictureSource) -> Result<ReadyPicture, String> {
    let _permit = WORKERS.acquire().await.map_err(|error| error.to_string())?;

    tokio::task::spawn_blocking(|| prepare_now(source))
        .await
        .map_err(|error| error.to_string())?
}

pub fn prepare_now(source: PictureSource) -> Result<ReadyPicture, String> {
    let prepared = whatsapp::prepare(source)?;
    let shown = prepared.picture().map(show).transpose()?;

    Ok(ReadyPicture {
        prepared: Arc::new(prepared),
        shown,
    })
}

fn show(jpeg: &[u8]) -> Result<ShownPicture, String> {
    Ok(ShownPicture {
        large: picture::decode_within(jpeg, SHOWN_SIDE)?,
        small: picture::decode_square(jpeg, SMALL_SIDE)?,
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::app::ChatMessage;
    use crate::app::layers::tests::{FRIEND, app_with_open_chat};

    fn update(app: &mut App, message: PicturesMessage) {
        let _ = app.update(Message::Pictures(message));
    }

    fn add(app: &mut App, count: usize) {
        let source = PictureSource::Bytes(Vec::new());

        update(app, PicturesMessage::Add(FRIEND.into(), vec![source; count]));
    }

    fn type_letter(app: &mut App, letter: char) {
        let edit = text_editor::Action::Edit(text_editor::Edit::Insert(letter));

        update(app, PicturesMessage::Type(edit));
    }

    #[test]
    fn each_picture_keeps_its_own_caption() {
        let mut app = app_with_open_chat();
        add(&mut app, 2);
        type_letter(&mut app, 'a');
        update(&mut app, PicturesMessage::Show(1));
        type_letter(&mut app, 'b');
        update(&mut app, PicturesMessage::Remove(0));

        let page = app.picture_page().expect("one is left");
        let shown = page.shown_picture().expect("it is shown");
        assert_eq!(shown.caption.text().trim(), "b");

        update(&mut app, PicturesMessage::Remove(0));
        assert!(app.picture_page().is_none());
    }

    #[test]
    fn escape_and_an_unfinished_picture_send_nothing() {
        let mut app = app_with_open_chat();
        let count = |app: &App| app.open_chat.as_ref().map(|chat| chat.messages.len());
        let before = count(&app);

        add(&mut app, 1);
        update(&mut app, PicturesMessage::Send);
        assert!(app.picture_page().is_some());

        let _ = app.update(Message::Escape);
        assert!(app.picture_page().is_none());
        assert!(app.open_chat.is_some());
        assert_eq!(count(&app), before);
    }

    #[test]
    fn pictures_wait_in_their_chat() {
        let mut app = app_with_open_chat();
        let open = |id: &str| Message::Chat(ChatMessage::Open(id.into()));
        add(&mut app, 2);
        type_letter(&mut app, 'a');

        let _ = app.update(open("2@s.whatsapp.net"));
        assert!(app.picture_page().is_none());

        // one of them fails in the meantime
        update(&mut app, PicturesMessage::Prepared(2, Err(String::from("no"))));

        let _ = app.update(open(FRIEND));
        let page = app.picture_page().expect("they are still there");
        assert_eq!(page.pictures.len(), 1);
        assert_eq!(page.pictures[0].caption.text().trim(), "a");
    }

    #[test]
    fn a_late_picture_does_not_land_on_another_page() {
        let mut app = app_with_open_chat();
        add(&mut app, 1);
        update(&mut app, PicturesMessage::Close);
        add(&mut app, 1);

        // the first one failed after its page was closed
        update(&mut app, PicturesMessage::Prepared(1, Err(String::from("no"))));
        assert_eq!(app.picture_page().map(|page| page.pictures.len()), Some(1));
        assert!(app.toast.is_none());
    }
}
