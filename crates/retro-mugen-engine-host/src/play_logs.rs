//! Keeps the logs of the matches that were played in the game's storage, where a person can
//! find them and send them to whoever studies how the computer plays ([`PlayLogShelf`]).
//!
//! Each match is one value, `play-log-` and a number that goes up with every match ever
//! kept. On a desktop the engine writes a value as a file of that name in the game's folder
//! under the user's data directory, so the logs are files someone can attach to a message.
//! The game says what a log holds (`retro_mugen_game::PlayLog`); here a last line is added with when
//! it was kept.
//!
//! Logs are kept only when asked for, with `--play-logs` on a desktop's command line. Storage
//! holds everything it keeps in memory too, so only the last few logs are kept, and a host
//! that can't show its files to a person records none ([`keeps_play_logs`]).

use std::fmt::Write;

use engine::Storage;

/// What every log's key starts with.
const KEY_START: &str = "play-log-";
/// How many digits a log's number is written with, so that the files sort in order.
const NUMBER_DIGITS: usize = 6;
/// How many logs are kept. The oldest goes as a new match starts. A log is a megabyte at
/// most and usually a fifth of that, and the storage of a game holds 16.
const MOST_LOGS_KEPT: u32 = 12;

/// The command-line flag that asks a desktop to keep play logs.
pub const PLAY_LOGS_FLAG: &str = "--play-logs";

/// Whether this run keeps play logs: only on a desktop, where what storage keeps is a file in a
/// folder of the user's, and only when its command line asks with [`PLAY_LOGS_FLAG`]. A
/// phone's and a browser's storage are out of a person's reach, and every log kept is memory
/// the game holds and a file written, so nobody records them without asking.
pub fn keeps_play_logs() -> bool {
    cfg!(any(target_os = "linux", target_os = "windows", target_os = "macos"))
        && asks_for_play_logs(std::env::args().skip(1))
}

/// Whether `arguments`, a command line without the program's name, holds [`PLAY_LOGS_FLAG`].
fn asks_for_play_logs(mut arguments: impl Iterator<Item = String>) -> bool {
    arguments.any(|argument| argument == PLAY_LOGS_FLAG)
}

/// The match whose log is being kept, as the game numbers it, and the number it is kept under.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Kept {
    match_number: u32,
    log_number: u32,
}

/// Keeps each match's log under a key of its own.
#[derive(Default)]
pub struct PlayLogShelf {
    current: Option<Kept>,
    /// Whether a log that couldn't be kept was told of: once is enough.
    told_of_a_failure: bool,
}

impl PlayLogShelf {
    /// Keeps `text`, the log so far of the match the game numbers `match_number`, in the
    /// place of what was kept of that match before; `unix_seconds` is when. The log of a new
    /// match takes the next number, and the oldest log goes when there are too many. A
    /// `finished` log is written out at once.
    pub fn keep(
        &mut self,
        storage: &mut Storage,
        match_number: u32,
        mut text: String,
        finished: bool,
        unix_seconds: u64,
    ) {
        let (kept, new) = match self.current {
            Some(kept) if kept.match_number == match_number => (kept, false),
            _ => {
                let kept = Kept {
                    match_number,
                    log_number: next_log_number(storage),
                };
                (kept, true)
            }
        };
        self.current = (!finished).then_some(kept);
        let _ = writeln!(
            text,
            "{{\"t\":\"kept\",\"unix_seconds\":{unix_seconds},\"finished\":{finished}}}"
        );
        match storage.set(&key_of(kept.log_number), text) {
            Ok(()) => {
                // An older log goes only once this one is kept in its place.
                if new {
                    forget_logs_before(storage, kept.log_number.saturating_sub(MOST_LOGS_KEPT - 1));
                    engine::log::info!(
                        "this match's log is kept as {} in the game's saved data",
                        key_of(kept.log_number)
                    );
                }
                if finished {
                    storage.flush();
                }
            }
            Err(error) => {
                // Nothing is kept under this number, so the next try of this match starts over.
                if new {
                    self.current = None;
                }
                if !self.told_of_a_failure {
                    self.told_of_a_failure = true;
                    engine::log::warn!("a match's log can't be kept: {error}");
                }
            }
        }
    }
}

fn key_of(log_number: u32) -> String {
    format!("{KEY_START}{log_number:0NUMBER_DIGITS$}")
}

/// The number a key was made from, when it is a log's.
fn log_number_of(key: &str) -> Option<u32> {
    key.strip_prefix(KEY_START)?.parse().ok()
}

/// One more than the highest number a log is kept under, or 1.
fn next_log_number(storage: &Storage) -> u32 {
    storage
        .keys()
        .filter_map(log_number_of)
        .max()
        .map_or(1, |highest| highest.saturating_add(1))
}

/// Lets go of every log kept under a number less than `first_kept`.
fn forget_logs_before(storage: &mut Storage, first_kept: u32) {
    let old: Vec<String> = storage
        .keys()
        .filter(|key| log_number_of(key).is_some_and(|number| number < first_kept))
        .map(str::to_string)
        .collect();
    for key in old {
        if let Err(error) = storage.remove(&key) {
            engine::log::warn!("an old match's log can't be let go of: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn arguments(words: &[&str]) -> impl Iterator<Item = String> {
        words
            .iter()
            .map(|word| word.to_string())
            .collect::<Vec<_>>()
            .into_iter()
    }

    #[test]
    fn play_logs_are_kept_only_when_the_command_line_asks() {
        assert!(!asks_for_play_logs(arguments(&[])));
        assert!(!asks_for_play_logs(arguments(&["--content", "/games/a"])));
        assert!(!asks_for_play_logs(arguments(&["--play-logs=yes", "--play-log"])));
        assert!(asks_for_play_logs(arguments(&["--play-logs"])));
        assert!(asks_for_play_logs(arguments(&["--content", "/games/a", "--play-logs"])));
    }

    use engine::host::{finish_storage_blocking, load_storage_blocking, StorageDriver};
    use engine::{FileStorage, MemoryStorage, StorageId};

    /// Storage loaded, as the engine does before the game starts, holding nothing.
    fn storage() -> Storage {
        let backend = Box::new(MemoryStorage::new());
        let (mut driver, mut storage) = StorageDriver::start(StorageId::new("play-logs-test"), backend).unwrap();
        assert!(driver.poll_load(&mut storage), "memory loads at once");
        storage
    }

    fn text_of(storage: &Storage, key: &str) -> String {
        String::from_utf8(storage.get(key).expect("kept").to_vec()).unwrap()
    }

    fn logs(storage: &Storage) -> Vec<String> {
        let mut keys: Vec<String> = storage.keys().map(str::to_string).collect();
        keys.sort();
        keys
    }

    #[test]
    fn a_match_keeps_one_log_and_the_next_match_another() {
        let mut storage = storage();
        let mut shelf = PlayLogShelf::default();
        shelf.keep(&mut storage, 1, "round one\n".to_string(), false, 10);
        shelf.keep(&mut storage, 1, "round one\nround two\n".to_string(), true, 20);
        assert_eq!(logs(&storage), ["play-log-000001"]);
        assert_eq!(
            text_of(&storage, "play-log-000001"),
            "round one\nround two\n{\"t\":\"kept\",\"unix_seconds\":20,\"finished\":true}\n"
        );
        shelf.keep(&mut storage, 2, "another\n".to_string(), true, 30);
        assert_eq!(logs(&storage), ["play-log-000001", "play-log-000002"]);
    }

    #[test]
    fn a_new_run_of_the_game_goes_on_from_the_logs_already_kept() {
        let mut storage = storage();
        PlayLogShelf::default().keep(&mut storage, 1, "first\n".to_string(), true, 1);
        // The game counts its matches from 1 again.
        PlayLogShelf::default().keep(&mut storage, 1, "second\n".to_string(), true, 2);
        assert_eq!(logs(&storage), ["play-log-000001", "play-log-000002"]);
        assert!(text_of(&storage, "play-log-000002").starts_with("second\n"));
    }

    #[test]
    fn only_the_last_logs_are_kept() {
        let mut storage = storage();
        let mut shelf = PlayLogShelf::default();
        for number in 1..=MOST_LOGS_KEPT + 3 {
            shelf.keep(&mut storage, number, "a match\n".to_string(), true, number as u64);
        }
        let kept = logs(&storage);
        assert_eq!(kept.len(), MOST_LOGS_KEPT as usize);
        assert_eq!(kept.first().map(String::as_str), Some("play-log-000004"));
        assert_eq!(
            kept.last().cloned(),
            Some(key_of(MOST_LOGS_KEPT + 3)),
            "the newest is there"
        );
    }

    /// How long the test waits for a file to be written.
    const WRITE_WAIT: Duration = Duration::from_secs(5);

    #[test]
    fn on_a_desktop_a_log_is_a_file_in_the_games_folder() {
        let root = std::env::temp_dir().join(format!("play-logs-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let backend = Box::new(FileStorage::new(&root));
        let (mut driver, mut storage) = StorageDriver::start(StorageId::new("play-logs-test"), backend).unwrap();
        load_storage_blocking(&mut driver, &mut storage, WRITE_WAIT).unwrap();

        let mut shelf = PlayLogShelf::default();
        shelf.keep(&mut storage, 1, "a match\n".to_string(), true, 40);
        assert!(finish_storage_blocking(&mut driver, &mut storage, WRITE_WAIT));

        let file = root.join("play-logs-test").join("play-log-000001.bin");
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "a match\n{\"t\":\"kept\",\"unix_seconds\":40,\"finished\":true}\n"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_log_that_cant_be_kept_costs_no_older_log() {
        let mut storage = storage();
        let mut shelf = PlayLogShelf::default();
        for number in 1..=MOST_LOGS_KEPT {
            shelf.keep(&mut storage, number, "a match\n".to_string(), true, 0);
        }
        let before = logs(&storage);
        // More than storage takes for one value.
        let too_long = "x".repeat(engine::MAX_STORAGE_VALUE_BYTES + 1);
        shelf.keep(&mut storage, MOST_LOGS_KEPT + 1, too_long, false, 0);
        assert_eq!(logs(&storage), before, "the twelve are all still there");
        // The same match kept again, shorter, takes the oldest one's place.
        shelf.keep(&mut storage, MOST_LOGS_KEPT + 1, "a match\n".to_string(), true, 0);
        let after = logs(&storage);
        assert_eq!(after.len(), MOST_LOGS_KEPT as usize);
        assert_eq!(after.last().cloned(), Some(key_of(MOST_LOGS_KEPT + 1)));
        assert_eq!(after.first().map(String::as_str), Some("play-log-000002"));
    }

    #[test]
    fn what_isnt_a_log_is_left_alone() {
        let mut storage = storage();
        storage.set("settings", "kept").unwrap();
        let mut shelf = PlayLogShelf::default();
        for number in 1..=MOST_LOGS_KEPT + 1 {
            shelf.keep(&mut storage, number, "a match\n".to_string(), true, 0);
        }
        assert_eq!(storage.get("settings"), Some("kept".as_bytes()));
        assert_eq!(log_number_of("settings"), None);
        assert_eq!(log_number_of("play-log-000012"), Some(12));
    }
}
