use super::{App, Search};
use crate::store::Chat;

// which chats the list shows
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    Unread,
    Groups,
    // a page of its own, archived chats are in none of the others
    Archived,
}

impl Filter {
    pub fn allows(self, chat: &Chat) -> bool {
        match self {
            Filter::Archived => chat.is_archived,
            _ if chat.is_archived => false,
            Filter::All => true,
            Filter::Unread => chat.is_unread(),
            Filter::Groups => chat.is_group(),
        }
    }
}

impl App {
    pub(super) fn choose_filter(&mut self, filter: Filter) {
        self.filter = filter;

        // the archive is a page without a search field
        if filter == Filter::Archived {
            self.search = Search::default();
        }
    }

    pub(super) fn show_all_chats(&mut self) {
        self.side = None;
        self.filter = Filter::All;
        self.search = Search::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat(id: &str, unread: u32) -> Chat {
        Chat {
            id: id.into(),
            name: "Budi".into(),
            unread,
            last: None,
            last_at: 0,
            muted_until: 0,
            is_pinned: false,
            is_archived: false,
            is_marked_unread: false,
            mentions: 0,
            has_left: false,
        }
    }

    #[test]
    fn filters_pick_the_right_chats() {
        let read = chat("1@s.whatsapp.net", 0);
        let unread = chat("2@s.whatsapp.net", 4);
        let group = chat("5@g.us", 0);
        let mut marked = chat("3@s.whatsapp.net", 0);
        marked.is_marked_unread = true;
        let mut archived = chat("6@g.us", 1);
        archived.is_archived = true;

        let chats = [&read, &unread, &group, &marked, &archived];
        let allowed_by = |filter: Filter| chats.map(|chat| filter.allows(chat));

        assert_eq!(allowed_by(Filter::All), [true, true, true, true, false]);
        assert_eq!(allowed_by(Filter::Unread), [false, true, false, true, false]);
        assert_eq!(allowed_by(Filter::Groups), [false, false, true, false, false]);
        assert_eq!(allowed_by(Filter::Archived), [false, false, false, false, true]);
    }
}
