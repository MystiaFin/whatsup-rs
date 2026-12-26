use rusqlite::{OptionalExtension, Result, params};

use super::Store;

// these two stay when another account is linked
pub const THEME: &str = "theme";
pub const NOTIFICATIONS: &str = "notifications";
// the hash of a password, and how long the window stays open without use
pub const APP_LOCK: &str = "app_lock";
pub const APP_LOCK_SECONDS: &str = "app_lock_seconds";
// the phone number of the account the chats belong to
pub const OWN_NUMBER: &str = "own_number";
// there when pins and archived chats still have to be asked for once
pub const RESYNC_CHATS: &str = "resync_chats";

// as they are written, with a space in between, last used first
pub const RECENT_EMOJIS: &str = "recent_emojis";
// from 0 for yellow to 5 for dark
pub const SKIN_TONE: &str = "skin_tone";

impl Store {
    pub fn setting(&self, name: &str) -> Result<Option<String>> {
        self.lock()
            .query_row("SELECT value FROM settings WHERE name = ?1", [name], |row| {
                row.get(0)
            })
            .optional()
    }

    pub fn set_setting(&self, name: &str, value: &str) -> Result<()> {
        self.lock().execute(
            "INSERT INTO settings (name, value) VALUES (?1, ?2)
             ON CONFLICT (name) DO UPDATE SET value = ?2",
            params![name, value],
        )?;

        Ok(())
    }

    pub fn remove_setting(&self, name: &str) -> Result<()> {
        self.lock()
            .execute("DELETE FROM settings WHERE name = ?1", [name])?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn another_account_keeps_only_the_theme() {
        let store = Store::open(Path::new(":memory:")).unwrap();

        assert_eq!(store.setting(THEME).unwrap(), None);

        store.set_setting(THEME, "dark").unwrap();
        store.set_setting(THEME, "light").unwrap();
        store.set_setting("resync_chats", "1").unwrap();
        store.clear().unwrap();

        assert_eq!(store.setting(THEME).unwrap().as_deref(), Some("light"));
        assert_eq!(store.setting("resync_chats").unwrap(), None);
    }
}
