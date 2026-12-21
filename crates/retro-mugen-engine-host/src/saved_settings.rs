//! Keeps the game's saved settings in the engine's storage, as text under the key the game names.
//!
//! Storage may be off, full or unwritable: then nothing is kept, the reason is logged, and the
//! game goes on with the settings it has. A Save is followed until storage has written it, so
//! the options screen says Saved only once it has, and Not Saved when storage refused or failed
//! to write it ([`SettingsSave`], [`SaveFollower`]). The same storage runs on every host, so this
//! holds for files on the desktop, Android and libretro and for the browser's storage alike.

use engine::prelude::*;
use mugen_config::SettingsKey;
use mugen_screens::SaveStatus;

/// One Save on its way to storage.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SettingsSave {
    /// Storage refused the text: nothing was kept.
    Refused,
    /// Storage holds the text and is writing it; the request says when it has.
    Writing(StorageFlush),
}

impl SettingsSave {
    /// How it went so far.
    pub fn status(self, storage: &Storage) -> SaveStatus {
        match self {
            SettingsSave::Refused => SaveStatus::NotSaved,
            SettingsSave::Writing(flush) => match storage.flush_status(flush) {
                StorageFlushStatus::Saving => SaveStatus::Saving,
                StorageFlushStatus::Saved => SaveStatus::Saved,
                StorageFlushStatus::Failed => SaveStatus::NotSaved,
            },
        }
    }
}

/// The last Save, followed once a frame until storage has written it: the game hears each
/// change of how it went, and nothing once it is saved.
#[derive(Debug, Default)]
pub struct SaveFollower {
    save: Option<SettingsSave>,
    told: Option<SaveStatus>,
}

impl SaveFollower {
    /// Follows `save` from now on, in place of the one before.
    pub fn follow(&mut self, save: SettingsSave) {
        self.save = Some(save);
        self.told = None;
    }

    /// How the Save followed went, when that changed since the game was last told.
    pub fn changed(&mut self, storage: &Storage) -> Option<SaveStatus> {
        let status = self.save?.status(storage);
        if status == SaveStatus::Saved {
            self.save = None;
        }
        if self.told == Some(status) {
            return None;
        }
        if status == SaveStatus::NotSaved {
            if let StorageStatus::Failed(reason) = storage.status() {
                engine::log::warn!("the settings weren't saved: {reason}");
            }
        }
        self.told = Some(status);
        Some(status)
    }
}

/// The text saved under `key`, if any. Bytes that aren't UTF-8 are logged and left out, so the
/// game starts from `mugen.cfg`'s settings.
pub fn read_saved_settings(storage: &Storage, key: &SettingsKey) -> Option<String> {
    let bytes = storage.get(key.as_str())?;
    match std::str::from_utf8(bytes) {
        Ok(text) => Some(text.to_string()),
        Err(error) => {
            engine::log::warn!("the settings saved as {key} aren't text ({error}); mugen.cfg's are used");
            None
        }
    }
}

/// Keeps `text` under `key`, and asks for it to be written now rather than with the next frames.
pub fn save_settings(storage: &mut Storage, key: &SettingsKey, text: &str) -> SettingsSave {
    match storage.set(key.as_str(), text) {
        Ok(()) => SettingsSave::Writing(storage.flush()),
        Err(error) => {
            engine::log::warn!("the settings can't be saved: {error}");
            SettingsSave::Refused
        }
    }
}

/// Lets go of what is saved under `key`.
pub fn forget_saved_settings(storage: &mut Storage, key: &SettingsKey) {
    match storage.remove(key.as_str()) {
        Ok(()) => {
            storage.flush();
        }
        Err(error) => engine::log::warn!("the saved settings can't be forgotten: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::host::StorageDriver;
    use engine::{FileStorage, MemoryStorage, StorageBackend, StorageChanges, StoredEntries};

    /// Storage loaded, as the engine does before the game starts, from what `saved` holds.
    fn storage(id: StorageId, saved: Vec<(String, Vec<u8>)>) -> Storage {
        let backend = Box::new(MemoryStorage::with_entries(saved));
        let (mut driver, mut storage) = StorageDriver::start(id, backend).unwrap();
        assert!(driver.poll_load(&mut storage), "memory loads at once");
        storage
    }

    fn key() -> SettingsKey {
        SettingsKey::of_config(b"[Options]\nDifficulty = 4\n")
    }

    const ID: StorageId = StorageId::new("settings-tests");

    #[test]
    fn reads_what_was_saved_before() {
        let saved = storage(ID, vec![(key().to_string(), b"[Settings]\nVersion = 1\n".to_vec())]);
        assert_eq!(
            read_saved_settings(&saved, &key()).as_deref(),
            Some("[Settings]\nVersion = 1\n")
        );
        assert_eq!(
            read_saved_settings(&saved, &SettingsKey::default()),
            None,
            "another game's"
        );
    }

    #[test]
    fn bytes_that_arent_text_are_left_out() {
        let saved = storage(ID, vec![(key().to_string(), vec![0xff, 0xfe, b'['])]);
        assert_eq!(read_saved_settings(&saved, &key()), None);
    }

    #[test]
    fn saves_and_forgets() {
        let mut storage = storage(ID, Vec::new());
        assert_eq!(read_saved_settings(&storage, &key()), None, "nothing saved yet");
        save_settings(&mut storage, &key(), "[Settings]\nVersion = 1\n");
        assert_eq!(
            read_saved_settings(&storage, &key()).as_deref(),
            Some("[Settings]\nVersion = 1\n")
        );
        assert_eq!(storage.status(), StorageStatus::Saving, "on its way to the backend");
        forget_saved_settings(&mut storage, &key());
        assert_eq!(read_saved_settings(&storage, &key()), None);
    }

    #[test]
    fn storage_that_is_off_keeps_nothing_and_the_game_goes_on() {
        let mut storage = storage(StorageId::unset(), Vec::new());
        let save = save_settings(&mut storage, &key(), "[Settings]\nVersion = 1\n");
        assert_eq!(save, SettingsSave::Refused);
        let mut follower = SaveFollower::default();
        follower.follow(save);
        assert_eq!(follower.changed(&storage), Some(SaveStatus::NotSaved), "never Saved");
        assert_eq!(follower.changed(&storage), None, "said once");
        forget_saved_settings(&mut storage, &key());
        assert_eq!(read_saved_settings(&storage, &key()), None);
    }

    /// A backend whose writes all fail, as a full disk or a browser that refuses its storage.
    struct FailingWrites;

    impl StorageBackend for FailingWrites {
        fn start_load(&mut self, _id: &str) -> anyhow::Result<()> {
            Ok(())
        }

        fn poll_load(&mut self) -> std::task::Poll<anyhow::Result<StoredEntries>> {
            std::task::Poll::Ready(Ok(StoredEntries::new()))
        }

        fn start_write(&mut self, _changes: StorageChanges) -> anyhow::Result<()> {
            Ok(())
        }

        fn poll_write(&mut self) -> std::task::Poll<anyhow::Result<()>> {
            std::task::Poll::Ready(Err(anyhow::anyhow!("no space left")))
        }
    }

    #[test]
    fn a_save_whose_write_fails_is_never_said_to_be_saved() {
        let (mut driver, mut storage) = StorageDriver::start(ID, Box::new(FailingWrites)).unwrap();
        assert!(driver.poll_load(&mut storage));
        let mut follower = SaveFollower::default();
        follower.follow(save_settings(&mut storage, &key(), "[Settings]\nVersion = 1\n"));
        let mut told: Vec<SaveStatus> = follower.changed(&storage).into_iter().collect();
        // Storage keeps trying; each try fails.
        for _ in 0..4 {
            driver.pump(&mut storage, std::time::Duration::ZERO);
            told.extend(follower.changed(&storage));
        }
        assert_eq!(told, [SaveStatus::Saving, SaveStatus::NotSaved]);
    }

    #[test]
    fn a_saved_save_is_there_after_a_restart() {
        let root = std::env::temp_dir().join(format!("retro-mugen-settings-restart-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let start = || {
            let (mut driver, mut storage) = StorageDriver::start(ID, Box::new(FileStorage::new(&root))).unwrap();
            assert!(driver.poll_load(&mut storage), "files load at once");
            (driver, storage)
        };

        let (mut driver, mut storage) = start();
        let mut follower = SaveFollower::default();
        follower.follow(save_settings(&mut storage, &key(), "[Settings]\nVersion = 1\n"));
        let mut told = Vec::new();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while told.last() != Some(&SaveStatus::Saved) {
            assert!(std::time::Instant::now() < deadline, "the write never ended: {told:?}");
            told.extend(follower.changed(&storage));
            driver.pump(&mut storage, std::time::Duration::ZERO);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(told, [SaveStatus::Saving, SaveStatus::Saved]);
        assert_eq!(follower.changed(&storage), None, "nothing more once saved");
        drop(driver);
        drop(storage);

        let (_, restarted) = start();
        assert_eq!(
            read_saved_settings(&restarted, &key()).as_deref(),
            Some("[Settings]\nVersion = 1\n")
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn settings_keys_are_valid_storage_keys() {
        let mut storage = storage(ID, Vec::new());
        save_settings(&mut storage, &SettingsKey::default(), "text");
        assert!(storage.contains_key(SettingsKey::default().as_str()));
    }
}
