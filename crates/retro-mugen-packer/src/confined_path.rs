//! [`confined_path`]: where a path from a game's content folder is on disk, refused unless every
//! part is a plain name that stays inside the folder on every host.

use std::io;
use std::path::{Component, Path, PathBuf};

/// What Windows reads as a drive letter's end or a stream's start, which a plain name can't hold.
const DRIVE_SEPARATOR: char = ':';

/// `path`, with `/` between its parts, inside `folder`. Every part must be one plain name: not
/// empty, not `.` or `..`, holding no `:` or `\`, and read by the host as a single normal part,
/// so no part can climb out, start at a disk's top or name a drive.
pub fn confined_path(folder: &Path, path: &str) -> io::Result<PathBuf> {
    let mut target = folder.to_path_buf();
    for part in path.split('/') {
        let mut components = Path::new(part).components();
        let plain = !part.contains([DRIVE_SEPARATOR, '\\'])
            && matches!(components.next(), Some(Component::Normal(_)))
            && components.next().is_none();
        if !plain {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{path} isn't a path inside the folder"),
            ));
        }
        target.push(part);
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_names_are_pushed() {
        let folder = Path::new("output");
        assert_eq!(
            confined_path(folder, "data/select.cache").unwrap(),
            folder.join("data").join("select.cache")
        );
        for refused in ["data/C:/evil.cache", "C:", "data/../x", "./x", "/x", "data//x", "a\\b"] {
            assert!(confined_path(folder, refused).is_err(), "{refused}");
        }
    }
}
