use std::time::Duration;

use iced::Task;

use super::{App, Connection, Message};

// the phone sends the chats in parts and does not say which one is the last
const QUIET_FOR: Duration = Duration::from_secs(30);

// the chats are arriving, after linking or from a part that came late
#[derive(Debug, Default)]
pub struct FirstLoad {
    // none until the phone says how much is there
    pub percent: Option<u32>,
    // counts what happened, so an old timer does not end it
    step: u64,
}

impl App {
    pub(super) fn expect_history(&mut self, percent: Option<u32>) {
        let load = self.first_load.get_or_insert_default();

        load.step += 1;
        load.percent = percent.or(load.percent);

        if self.connection == Connection::Online {
            self.connection = Connection::Syncing;
        }
    }

    pub(super) fn wait_for_quiet(&mut self) -> Task<Message> {
        let Some(load) = &mut self.first_load else {
            return Task::none();
        };

        load.step += 1;

        let step = load.step;
        let wait = async { tokio::time::sleep(QUIET_FOR).await };

        Task::perform(wait, move |()| Message::HistoryIsQuiet(step))
    }

    pub(super) fn finish_first_load(&mut self, step: u64) -> Task<Message> {
        // without a connection nothing can arrive, the next one waits again
        if self.connection != Connection::Syncing {
            return Task::none();
        }

        if self.first_load.take_if(|load| load.step == step).is_none() {
            return Task::none();
        }

        self.connection = Connection::Online;

        self.fetch_waiting_avatars()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use crate::whatsapp::Update;
    use std::path::Path;
    use std::sync::Arc;

    #[test]
    fn the_chats_count_as_loading_until_nothing_came_for_a_while() {
        let store = Store::open(Path::new(":memory:")).expect("failed to open store");
        let (mut app, _) = App::new(Arc::new(store));

        for update in [
            Update::Paired,
            Update::Connected,
            Update::HistoryStarted(Some(40)),
            Update::HistoryImported { is_complete: true },
        ] {
            let _ = app.apply(update);
        }

        let load = app.first_load.as_ref().expect("it is still loading");
        let last_step = load.step;
        assert_eq!(load.percent, Some(40));

        let _ = app.finish_first_load(last_step - 1);
        assert_eq!(app.connection, Connection::Syncing);

        let _ = app.finish_first_load(last_step);
        assert_eq!(app.connection, Connection::Online);
        assert!(app.first_load.is_none());
    }

    #[test]
    fn a_normal_start_loads_nothing() {
        let store = Store::open(Path::new(":memory:")).expect("failed to open store");
        let (mut app, _) = App::new(Arc::new(store));

        let _ = app.apply(Update::Connected);
        assert_eq!(app.connection, Connection::Online);
    }
}
