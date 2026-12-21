//! [`replace_inside`]: a file of a prepared folder written whole or not at all, and only inside
//! that folder.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

use crate::confined_path::confined_path;
use crate::resolved_path::resolved;

/// What a file being written ends with until it is whole.
const UNFINISHED_SUFFIX: &str = "unfinished";
/// How many names are tried for the file being written before giving up: each is new, and one
/// is taken only when no file has it, so only files someone else made at that moment collide.
const MOST_UNFINISHED_NAMES: u32 = 64;

/// Writes `bytes` to `path`, with `/` between its parts, inside `folder`, whole or not at all.
///
/// The path's parts must be plain names ([`confined_path`]), and its folder, once every link on
/// the way is followed, must still be inside `folder`: a folder of the game that is a link to
/// elsewhere is refused. The bytes go to a new file beside the target, made only if no file has
/// its name, so no other file is truncated or followed, and that file is then renamed over the
/// target. The target's folder is made if needed.
pub fn replace_inside(folder: &Path, path: &str, bytes: &[u8]) -> io::Result<()> {
    let target = confined_path(folder, path)?;
    let parent = target.parent().unwrap_or(folder);
    let top = fs::canonicalize(folder)?;
    let outside = || io::Error::new(io::ErrorKind::InvalidInput, format!("{path} leads outside the folder"));
    if !resolved(parent).starts_with(&top) {
        return Err(outside());
    }
    fs::create_dir_all(parent)?;
    if !fs::canonicalize(parent)?.starts_with(&top) {
        return Err(outside());
    }
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    for attempt in 0..MOST_UNFINISHED_NAMES {
        let unfinished = parent.join(format!(".{name}.{}.{attempt}.{UNFINISHED_SUFFIX}", std::process::id()));
        let mut file = match OpenOptions::new().write(true).create_new(true).open(&unfinished) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };
        let written = file
            .write_all(bytes)
            .and_then(|()| file.sync_all())
            .and_then(|()| fs::rename(&unfinished, &target));
        if written.is_err() {
            let _ = fs::remove_file(&unfinished);
        }
        return written;
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!("no free name beside {path} to write it to"),
    ))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_written_only_inside_its_folder_and_beside_nothing_it_follows() {
        // Beside the test program, in the build's own folder.
        let runs = std::env::current_exe()
            .unwrap()
            .with_file_name("a_file_is_written_only_inside_its_folder");
        let _ = fs::remove_dir_all(&runs);
        let (game, elsewhere) = (runs.join("game"), runs.join("elsewhere"));
        fs::create_dir_all(game.join("data")).unwrap();
        fs::create_dir_all(&elsewhere).unwrap();
        // A file with the name a careless writer would use, linked to a file outside.
        let victim = elsewhere.join("victim");
        fs::write(&victim, b"kept").unwrap();
        std::os::unix::fs::symlink(&victim, game.join("data/select.cache.unfinished")).unwrap();
        replace_inside(&game, "data/select.cache", b"cache").unwrap();
        assert_eq!(fs::read(game.join("data/select.cache")).unwrap(), b"cache");
        assert_eq!(fs::read(&victim).unwrap(), b"kept");
        // A folder of the game that is a link to elsewhere.
        std::os::unix::fs::symlink(&elsewhere, game.join("linked")).unwrap();
        assert!(replace_inside(&game, "linked/select.cache", b"cache").is_err());
        assert!(!elsewhere.join("select.cache").exists());
        fs::remove_dir_all(&runs).unwrap();
    }
}
