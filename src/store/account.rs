use tokio::sync::{RwLockReadGuard, RwLockWriteGuard};

use super::Store;

/// Downloads can end after the device was linked again. They remember the account they
/// started with and hold it while they save, so nothing of the old one comes back.
impl Store {
    pub async fn account(&self) -> u64 {
        *self.account.read().await
    }

    /// An error means that the account is gone.
    pub async fn hold_account(&self, account: u64) -> Result<RwLockReadGuard<'_, u64>, String> {
        let current = self.account.read().await;

        if *current != account {
            return Err("this device was linked again".into());
        }

        Ok(current)
    }

    /// Waits for what is being saved. Nothing else is until the guard is dropped.
    pub async fn change_account(&self) -> RwLockWriteGuard<'_, u64> {
        let mut account = self.account.write().await;
        *account += 1;

        account
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::futures::FutureExt;
    use std::path::Path;

    #[test]
    fn late_answers_are_not_saved_for_the_next_account() {
        let store = Store::open(Path::new(":memory:")).unwrap();
        let old = store.account().now_or_never().unwrap();

        let saving = store.hold_account(old).now_or_never().unwrap().unwrap();
        assert!(store.change_account().now_or_never().is_none());
        drop(saving);

        let forgetting = store.change_account().now_or_never().unwrap();
        assert!(store.hold_account(old).now_or_never().is_none());
        drop(forgetting);

        assert!(store.hold_account(old).now_or_never().unwrap().is_err());

        let new = store.account().now_or_never().unwrap();
        assert!(store.hold_account(new).now_or_never().unwrap().is_ok());
    }
}
