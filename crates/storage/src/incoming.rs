//! A database that came from the owner's other device. It waits in a folder of
//! its own until it is known to be sound, and then takes the place of the old one.
use crate::{MIGRATIONS, ReadError, Store};
use rusqlite::{Connection, OpenFlags};
use std::{
    fs,
    io::Write,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

const FILE: &str = "balances.sqlite3";

pub struct Incoming {
    dir: PathBuf,
    folder: PathBuf,
}

impl Incoming {
    /// Checks the database and brings it up to date. Nothing in `dir` changes.
    pub fn new(dir: &Path, data: &[u8]) -> Result<Self, ReadError> {
        let failed = |_: std::io::Error| ReadError::Failed;
        let folder = dir.join("incoming");
        // What an earlier try left behind.
        let _ = fs::remove_dir_all(&folder);
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&folder)
            .map_err(failed)?;
        let incoming = Self {
            dir: dir.into(),
            folder,
        };
        let file = incoming.folder.join(FILE);
        let mut out = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&file)
            .map_err(failed)?;
        out.write_all(data).map_err(failed)?;
        out.sync_all().map_err(failed)?;
        drop(out);
        let db = Connection::open_with_flags(&file, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let version: u32 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version as usize > MIGRATIONS.len() {
            return Err(ReadError::OtherVersion);
        }
        let sound: String = db.pragma_query_value(None, "quick_check", |row| row.get(0))?;
        // Every database of Momoni has a version. An empty file would pass as sound.
        if version == 0 || sound != "ok" {
            return Err(ReadError::Failed);
        }
        drop(db);
        incoming.store()?;
        Ok(incoming)
    }

    /// The waiting database, to change something in it first.
    pub fn store(&self) -> Result<Store, ReadError> {
        Ok(Store::open(&self.folder)?)
    }

    /// Replaces the database in the folder. Nothing may have that one open.
    pub fn install(self) -> Result<(), ReadError> {
        fs::rename(self.folder.join(FILE), self.dir.join(FILE)).map_err(|_| ReadError::Failed)
    }
}

/// When the database in this folder was put there, in seconds.
pub fn arrived(dir: &Path) -> Option<i64> {
    let made = fs::metadata(dir.join(FILE)).ok()?.created().ok()?;
    let since = made.duration_since(std::time::UNIX_EPOCH).ok()?;
    i64::try_from(since.as_secs()).ok()
}

impl Drop for Incoming {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("momoni-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_sound_database_takes_the_place_of_the_old_one() {
        let dir = folder("incoming");
        let mut mac = Store::session().unwrap();
        mac.set_setting("mac", true).unwrap();
        let copy = mac.copy().unwrap();
        Store::open(&dir)
            .unwrap()
            .set_setting("phone", true)
            .unwrap();

        let incoming = Incoming::new(&dir, &copy).unwrap();
        incoming
            .store()
            .unwrap()
            .set_setting("added", true)
            .unwrap();
        assert!(Store::open(&dir).unwrap().setting("phone").unwrap());
        incoming.install().unwrap();

        let store = Store::open(&dir).unwrap();
        for (name, on) in [("mac", true), ("added", true), ("phone", false)] {
            assert_eq!(store.setting(name).unwrap(), on, "{name}");
        }
        assert!(!dir.join("incoming").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn anything_else_is_refused_and_changes_nothing() {
        let dir = folder("refused");
        Store::open(&dir)
            .unwrap()
            .set_setting("phone", true)
            .unwrap();
        let mut newer = Store::session().unwrap();
        let next = MIGRATIONS.len() as u32 + 1;
        newer.0.pragma_update(None, "user_version", next).unwrap();
        let cut = {
            let mut whole = Store::session().unwrap().copy().unwrap();
            whole.truncate(whole.len() / 2);
            whole
        };
        for (data, error) in [
            (newer.copy().unwrap(), ReadError::OtherVersion),
            (
                b"not a database, but long enough".to_vec(),
                ReadError::Failed,
            ),
            (vec![], ReadError::Failed),
            (cut, ReadError::Failed),
        ] {
            assert_eq!(Incoming::new(&dir, &data).err(), Some(error));
        }
        assert!(Store::open(&dir).unwrap().setting("phone").unwrap());
        assert!(!dir.join("incoming").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
