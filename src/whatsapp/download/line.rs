use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::sync::oneshot;

// what comes on screen together asks one after the other, the oldest first. this waits until
// all of them are in line, so the newest can go first
const SAME_MOMENT: Duration = Duration::from_millis(15);

// lets a few in at a time, and always the newest of those who wait
pub struct Line {
    inside: Mutex<Inside>,
}

struct Inside {
    free_places: usize,
    waiting: Vec<Waiting>,
}

struct Waiting {
    sent_at: i64,
    call: oneshot::Sender<Turn>,
}

// gives its place to the next one when it is dropped
pub struct Turn {
    line: &'static Line,
}

impl Line {
    pub const fn new(places: usize) -> Self {
        Self {
            inside: Mutex::new(Inside {
                free_places: places,
                waiting: Vec::new(),
            }),
        }
    }

    // none only when the line itself is gone
    pub async fn wait(&'static self, sent_at: i64) -> Option<Turn> {
        let (call, called) = oneshot::channel();

        self.lock().waiting.push(Waiting { sent_at, call });
        tokio::time::sleep(SAME_MOMENT).await;
        self.call_next();

        called.await.ok()
    }

    fn lock(&self) -> MutexGuard<'_, Inside> {
        self.inside.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn call_next(&'static self) {
        while let Some(next) = self.take_newest() {
            // when it left in the meantime, the turn is dropped and calls the one after it
            let _ = next.call.send(Turn { line: self });
        }
    }

    fn take_newest(&self) -> Option<Waiting> {
        let mut inside = self.lock();

        // scrolled away
        inside.waiting.retain(|waiting| !waiting.call.is_closed());

        if inside.free_places == 0 {
            return None;
        }

        let mut newest: Option<usize> = None;

        for (place, waiting) in inside.waiting.iter().enumerate() {
            let is_newer = newest.is_none_or(|best| waiting.sent_at > inside.waiting[best].sent_at);

            if is_newer {
                newest = Some(place);
            }
        }

        let next = inside.waiting.swap_remove(newest?);
        inside.free_places -= 1;

        Some(next)
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        self.line.lock().free_places += 1;
        self.line.call_next();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[tokio::test]
    async fn the_newest_goes_first_and_the_others_follow() {
        static LINE: Line = Line::new(1);

        let order = Arc::new(Mutex::new(Vec::new()));
        let mut tasks = Vec::new();

        for sent_at in [1, 3, 2] {
            let order = order.clone();

            tasks.push(tokio::spawn(async move {
                let _turn = LINE.wait(sent_at).await.expect("the line is static");

                order.lock().expect("no test panicked").push(sent_at);
            }));
        }

        for task in tasks {
            task.await.expect("no task panicked");
        }

        assert_eq!(*order.lock().expect("no test panicked"), [3, 2, 1]);
    }

    #[tokio::test]
    async fn who_leaves_does_not_keep_the_place() {
        static LINE: Line = Line::new(1);

        let first = LINE.wait(1).await.expect("the line is static");
        let impatient = tokio::spawn(LINE.wait(3));
        let patient = tokio::spawn(LINE.wait(2));

        tokio::time::sleep(SAME_MOMENT * 2).await;
        impatient.abort();
        let _ = impatient.await;
        drop(first);

        let turn = patient.await.expect("the task did not panic");
        assert!(turn.is_some());
        drop(turn);

        assert_eq!(LINE.lock().free_places, 1);
    }
}
