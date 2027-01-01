//! The select cache step, after the case repair: `select.cache`, what the select and
//! versus screens show of every character in one file, so they needn't open each character's
//! files. It is written where the motif's `[Files] select.cache` points, found the way the game
//! looks for it, and the key `select.cache = select.cache` is added to the motif's `[Files]`
//! sections that lack it. The game works without the cache: characters missing from it are read
//! from their own files, so a cache that can't be made is a warning, never a failure.
//!
//! `import` runs it on its output, and `select-cache <folder>` on a folder already prepared.

use std::fmt;
use std::path::Path;

use mugen_file_system::FileAnswer;
use mugen_screens::{make_game_select_cache, GameSelectCache, SelectCache, SelectCacheError, SELECT_CACHE_FILE_NAME};
use mugen_text::TextFile;

use crate::confined_path::confined_path;
use crate::disk_files::DiskFolder;
use crate::file_replacement::replace_inside;
use crate::line_rewrite::with_line_after;
use crate::references::{entry_line, sections_in_every_language};

/// The motif's key naming the cache.
const SELECT_CACHE_KEY: &str = "select.cache";

/// What the step did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SelectCacheOutcome {
    Written {
        /// Where the cache is, from the content folder.
        path: String,
        characters: usize,
        /// The characters it doesn't hold, and why.
        left_out: Vec<String>,
        /// The motif, when the key was added to it.
        key_added_to: Option<String>,
    },
    /// No cache could be made: the game reads every character from its own files.
    Failed(String),
}

impl fmt::Display for SelectCacheOutcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Written {
                path,
                characters,
                left_out,
                key_added_to,
            } => {
                write!(formatter, "{path} written, {characters} characters")?;
                if !left_out.is_empty() {
                    write!(
                        formatter,
                        ", {} left out (they are read from their own files)",
                        left_out.len()
                    )?;
                }
                if let Some(motif) = key_added_to {
                    write!(formatter, "; `{SELECT_CACHE_KEY}` added to {motif}'s [Files]")?;
                }
                Ok(())
            }
            Self::Failed(reason) => write!(
                formatter,
                "warning: not written, {reason}; the game works without it, reading each character's files"
            ),
        }
    }
}

/// What the step writes: the cache, and the motif when it gains the key.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SelectCacheFiles {
    pub cache_path: String,
    pub cache_bytes: Vec<u8>,
    /// The motif's path and its new bytes, when the key is added.
    pub motif: Option<(String, Vec<u8>)>,
    pub characters: usize,
    pub left_out: Vec<String>,
}

/// Where the game finds the select list `made`'s motif names, as it looks for it.
fn roster_path(made: &GameSelectCache, read: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> Option<String> {
    let written = made.motif.files.select.as_ref()?;
    made.motif
        .file_candidates(written)
        .into_iter()
        .find(|candidate| read(candidate).is_some())
}

/// Works out the select cache of the game whose files `read` gives, by their path from the
/// content folder, and where it goes.
pub fn plan_select_cache(read_game: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> Result<SelectCacheFiles, String> {
    // Every file the step reads: the configuration, the motif, the roster and each character's
    // files. The cache never takes the place of one, in any case.
    let mut read_files: Vec<String> = Vec::new();
    let mut recording = |path: &str| {
        let bytes = read_game(path);
        if bytes.is_some() && !read_files.iter().any(|read| read == path) {
            read_files.push(path.to_string());
        }
        bytes
    };
    let read: &mut dyn FnMut(&str) -> Option<Vec<u8>> = &mut recording;
    let mut made = make_game_select_cache(read)?;
    let written = made
        .motif
        .files
        .select_cache
        .clone()
        .unwrap_or_else(|| SELECT_CACHE_FILE_NAME.to_string());
    let motif_text = TextFile::from_bytes(&made.motif_bytes);
    let mut motif_bytes = made.motif_bytes.clone();
    // Each language's `[Files]` replaces the whole section, so each names the cache. From the
    // last section up, so an added line doesn't move the ones above it.
    let lacking: Vec<u32> = sections_in_every_language(&motif_text, "Files")
        .filter(|section| entry_line(section, SELECT_CACHE_KEY).is_none())
        .map(|section| section.location().line)
        .collect();
    for header in lacking.iter().rev() {
        motif_bytes = with_line_after(&motif_bytes, *header, &format!("{SELECT_CACHE_KEY} = {written}"));
    }
    // A motif that is its own select list changes with the key, and the cache holds the hash of
    // the roster the game reads: it is made again from the motif as it will be written.
    if !lacking.is_empty() && roster_path(&made, read).as_ref() == Some(&made.motif_path) {
        let motif_path = made.motif_path.clone();
        let edited = motif_bytes.clone();
        made = make_game_select_cache(&mut |path| {
            if path == motif_path {
                Some(edited.clone())
            } else {
                read(path)
            }
        })?;
    }
    let candidates = made.motif.file_candidates(&written);
    // Where the game finds the cache first: an existing one's place, else the first it tries.
    // Read as it is, not among the files the cache is made from, which it mustn't replace.
    let existing = candidates
        .iter()
        .find_map(|candidate| read_game(candidate).map(|bytes| (candidate.clone(), bytes)));
    let cache_path = match existing {
        // Only a select cache is replaced: a key naming any other file, such as the roster
        // itself, would destroy it.
        Some((path, bytes)) if !is_select_cache(&bytes) => {
            return Err(format!(
                "the motif's select.cache names {path}, a file that isn't a select cache, so it is left alone"
            ))
        }
        Some((path, _)) => path,
        None => candidates
            .first()
            .cloned()
            .ok_or("the motif's select.cache names no path")?,
    };
    // On a disk where case doesn't matter, `SELECT.DEF` is the roster `select.def`.
    if let Some(game_file) = read_files.iter().find(|path| path.eq_ignore_ascii_case(&cache_path)) {
        return Err(format!(
            "the motif's select.cache names {cache_path}, which is {game_file} where case doesn't matter, so it is left alone"
        ));
    }
    Ok(SelectCacheFiles {
        cache_path,
        cache_bytes: made.bytes,
        motif: (!lacking.is_empty()).then(|| (made.motif_path.clone(), motif_bytes)),
        characters: made.characters,
        left_out: made.left_out,
    })
}

/// Whether `bytes` are a select cache, which the step may replace: one it reads, or one of another
/// version, such as an earlier build's, which is made again.
fn is_select_cache(bytes: &[u8]) -> bool {
    matches!(
        SelectCache::from_bytes(bytes.into()),
        Ok(_) | Err(SelectCacheError::UnknownVersion(_))
    )
}

/// Writes the select cache of the game in `folder`, and names it in its motif.
pub fn write_select_cache(folder: &Path) -> SelectCacheOutcome {
    let mut disk = DiskFolder::new(folder);
    let mut read = |path: &str| match disk.read(path) {
        FileAnswer::Found(bytes) => Some(bytes.to_vec()),
        _ => None,
    };
    let files = match plan_select_cache(&mut read) {
        Ok(files) => files,
        Err(reason) => return SelectCacheOutcome::Failed(reason),
    };
    if let Err(reason) = check_destination(folder, &files.cache_path) {
        return SelectCacheOutcome::Failed(reason);
    }
    // The motif's key may name any path: it is written only inside the folder.
    let write = |path: &str, bytes: &[u8]| replace_inside(folder, path, bytes);
    if let Err(error) = write(&files.cache_path, &files.cache_bytes) {
        return SelectCacheOutcome::Failed(format!("{}: {error}", files.cache_path));
    }
    if let Some((motif_path, bytes)) = &files.motif {
        if let Err(error) = write(motif_path, bytes) {
            return SelectCacheOutcome::Failed(format!("{motif_path}: {error}"));
        }
    }
    SelectCacheOutcome::Written {
        path: files.cache_path,
        characters: files.characters,
        left_out: files.left_out,
        key_added_to: files.motif.map(|(path, _)| path),
    }
}

/// Refuses to replace what is on disk at `path` inside `folder` unless it is nothing or a select
/// cache. The disk is asked itself, not through the game's exact spelling, so a destination that
/// is another file where case doesn't matter, a link, or a file that can't be read is refused.
fn check_destination(folder: &Path, path: &str) -> Result<(), String> {
    let target = confined_path(folder, path).map_err(|error| error.to_string())?;
    let refused = |what: &str| Err(format!("{path} is {what}, so it is left alone"));
    match std::fs::symlink_metadata(&target) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => refused(&format!("a file that can't be checked ({error})")),
        Ok(metadata) if !metadata.is_file() => refused("a link or a folder"),
        Ok(_) => match std::fs::read(&target) {
            Ok(bytes) if is_select_cache(&bytes) => Ok(()),
            Ok(_) => refused("a file that isn't a select cache"),
            Err(error) => refused(&format!("a file that can't be read ({error})")),
        },
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn only_nothing_or_a_select_cache_is_replaced_on_disk() {
        // Beside the test program, in the build's own folder.
        let game = std::env::current_exe()
            .unwrap()
            .with_file_name("only_nothing_or_a_select_cache_is_replaced_on_disk");
        let _ = std::fs::remove_dir_all(&game);
        std::fs::create_dir_all(game.join("data/folder")).unwrap();
        // A link that leads nowhere reads as no file, but is one on disk.
        std::os::unix::fs::symlink(game.join("nowhere"), game.join("data/link")).unwrap();
        assert!(check_destination(&game, "data/select.cache").is_ok());
        assert!(check_destination(&game, "data/link").is_err());
        assert!(check_destination(&game, "data/folder").is_err());
        std::fs::remove_dir_all(&game).unwrap();
    }
}
