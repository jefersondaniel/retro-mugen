//! [`resolved`]: where a path is once every link on its way is followed, even when its last
//! folders aren't made yet.

use std::fs;
use std::path::{Component, Path, PathBuf};

/// Where `path` is once every link on its way is followed: the nearest folder of it that exists,
/// resolved, with the parts not made yet after it. A path under a link to another folder is so
/// found inside that folder before any of its own folders are made. Each `..` climbs from the
/// folder before it as the disk has it, links followed, as making the folders would: so
/// `missing/../game` is `game`.
pub fn resolved(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut current = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::ParentDir => {
                current = nearest_resolved(&current);
                current.pop();
            }
            Component::CurDir => {}
            other => current.push(other),
        }
    }
    nearest_resolved(&current)
}

/// `path`, with no `..` in it, its nearest existing folder resolved and the rest after it.
fn nearest_resolved(path: &Path) -> PathBuf {
    let mut existing = path;
    let mut not_made = Vec::new();
    loop {
        if let Ok(found) = fs::canonicalize(existing) {
            return not_made.iter().rev().fold(found, |path, part| path.join(part));
        }
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(part)) => {
                not_made.push(part.to_owned());
                existing = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}
