use std::path::{Path, PathBuf};

use rusqlite::{OptionalExtension, Result, params};

use super::Store;
use super::contacts::resolve_id;

/// The last answer about a profile picture, no path means there is none to see.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedAvatar {
    pub picture_id: Option<String>,
    pub path: Option<PathBuf>,
    /// unix seconds, 0 when the picture is known to be outdated
    pub checked_at: i64,
}

impl Store {
    pub fn avatar(&self, id: &str) -> Result<Option<SavedAvatar>> {
        let connection = self.lock();
        let id = resolve_id(&connection, id)?;

        connection
            .query_row(
                "SELECT picture_id, path, checked_at FROM avatars WHERE id = ?1",
                [id],
                |row| {
                    Ok(SavedAvatar {
                        picture_id: row.get(0)?,
                        path: row.get::<_, Option<String>>(1)?.map(PathBuf::from),
                        checked_at: row.get(2)?,
                    })
                },
            )
            .optional()
    }

    pub fn save_avatar(&self, id: &str, avatar: &SavedAvatar) -> Result<()> {
        let connection = self.lock();
        let id = resolve_id(&connection, id)?;
        let path = avatar.path.as_deref().map(Path::to_string_lossy);

        connection.execute(
            "INSERT OR REPLACE INTO avatars (id, picture_id, path, checked_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![id, avatar.picture_id, path, avatar.checked_at],
        )?;

        Ok(())
    }

    /// Keeps the old picture until the new one is here.
    pub fn expire_avatar(&self, id: &str) -> Result<()> {
        let connection = self.lock();
        let id = resolve_id(&connection, id)?;

        connection.execute("UPDATE avatars SET checked_at = 0 WHERE id = ?1", [id])?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avatar_is_saved_expired_and_cleared() {
        let store = Store::open(Path::new(":memory:")).unwrap();
        let id = "1@s.whatsapp.net";
        let mut avatar = SavedAvatar {
            picture_id: Some("77".into()),
            path: Some("/tmp/a.jpg".into()),
            checked_at: 50,
        };

        store.save_avatar(id, &avatar).unwrap();
        assert_eq!(store.avatar(id).unwrap(), Some(avatar.clone()));

        store.expire_avatar(id).unwrap();
        avatar.checked_at = 0;
        assert_eq!(store.avatar(id).unwrap(), Some(avatar));

        store.clear().unwrap();
        assert_eq!(store.avatar(id).unwrap(), None);
    }
}
