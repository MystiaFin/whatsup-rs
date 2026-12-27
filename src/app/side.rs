use super::{CallsPage, App, ContactForm, NewChat, NewGroup, Settings};

// stands in the place of the list of chats
pub enum SidePage {
    NewChat(NewChat),
    Contact(ContactForm),
    NewGroup(NewGroup),
    Settings(Settings),
    Calls(CallsPage),
}

impl App {
    // returns false when the list is there already
    pub(super) fn leave_side_page(&mut self) -> bool {
        match self.side.take() {
            None => false,
            Some(SidePage::Calls(_)) => true,
            Some(SidePage::NewChat(mut page)) => {
                if page.number.take().is_some() {
                    self.side = Some(SidePage::NewChat(page));
                }

                true
            }
            Some(SidePage::Settings(mut page)) => {
                page.profile.edit = None;
                page.lock = Default::default();

                if page.part.take().is_some() {
                    self.side = Some(SidePage::Settings(page));
                }

                true
            }
            // a contact is also changed from its own page
            Some(SidePage::Contact(form)) if form.id.is_some() => true,
            Some(SidePage::Contact(_)) => {
                self.show_new_chat();

                true
            }
            Some(SidePage::NewGroup(mut page)) => {
                if page.details.take().is_some() {
                    self.side = Some(SidePage::NewGroup(page));
                } else {
                    self.show_new_chat();
                }

                true
            }
        }
    }

    pub(super) fn reload_side_page(&mut self) -> rusqlite::Result<()> {
        match &mut self.side {
            Some(SidePage::NewChat(page)) => page.contacts = self.store.contacts()?,
            Some(SidePage::NewGroup(page)) => page.contacts = self.store.contacts()?,
            Some(SidePage::Contact(_) | SidePage::Settings(_) | SidePage::Calls(_)) | None => {}
        }

        Ok(())
    }
}
