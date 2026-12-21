//! [`WrittenForm`]: how a written path stands for a file, and how it is spelled again so that
//! it names the file by its final names, keeping everything else it was written with: its
//! separators, its `.` and `..`, and the parts the search adds.

use mugen_file_system::{join, normalize};

use crate::references::ByteSpan;

/// What separates the parts of a written path. Both are written, sometimes in one path.
const SEPARATORS: [char; 2] = ['/', '\\'];
/// What the select list adds to a character's name that has no extension.
const DEFINITION_EXTENSION: &str = ".def";

/// How a written path names a file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WrittenForm {
    /// A path, joined to a folder of the search.
    Path,
    /// A select list character: `kfm` for `chars/kfm/kfm.def`, `kfm/kfm` for the same file, or a
    /// path inside `chars`.
    CharacterName,
    /// A path that ends with a separator, `stages/`: it names a folder, so no file.
    Folder,
    /// A select list character written as an archive in `chars/`, `suave.zip` or
    /// `suave.zip:newsuave.def` ([`crate::character_archive_name`]). The import unpacks the
    /// archive, so the row is always written again, as a path inside `chars/` to the
    /// definition unpacked.
    CharacterArchive,
    /// Music, which the game searches for in several places
    /// ([`crate::references::SearchRule::MusicFromRoot`]) and retro-mugen reads from one: from
    /// the content folder, or from the folder of the file that names it. Music found where
    /// retro-mugen doesn't read it is written again as the path retro-mugen reads.
    Music(MusicBase),
}

/// The one place retro-mugen reads music from, as its loaders do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MusicBase {
    /// The content folder: a motif's and a stage's music.
    Root,
    /// The folder of the file that names it: a storyboard's music.
    FileFolder,
}

/// A part of a written path and where it is in the text.
struct WrittenPart<'a> {
    text: &'a str,
    span: ByteSpan,
}

/// The parts of `written` that name something, `.` and `..` and empty parts left out, and of
/// those only the ones that are still in the path once each `..` has removed the part before it.
fn surviving_parts(written: &str) -> Vec<WrittenPart<'_>> {
    let mut parts: Vec<WrittenPart> = Vec::new();
    let mut start = 0;
    for text in written.split(SEPARATORS) {
        let span = ByteSpan {
            start,
            end: start + text.len(),
        };
        start = span.end + 1;
        match text {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            text => parts.push(WrittenPart { text, span }),
        }
    }
    parts
}

impl WrittenForm {
    /// `written` spelled again to name the file at `final_path`, when the search turned it into
    /// `candidate` and `candidate` names that file ignoring case. `None` when a part the search
    /// added, not written, would have to change, or when the written parts don't line up with
    /// the candidate. `folder` is the folder of the file the path is written in.
    pub fn respelled(self, written: &str, candidate: &str, final_path: &str, folder: &str) -> Option<String> {
        if let Self::Music(base) = self {
            let read = match base {
                MusicBase::Root => normalize(written),
                MusicBase::FileFolder => join(folder, written),
            };
            if candidate != read {
                return Some(match base {
                    MusicBase::Root => final_path.to_string(),
                    MusicBase::FileFolder => relative_path(folder, final_path),
                });
            }
        }
        let candidate_parts: Vec<&str> = candidate.split('/').collect();
        let final_parts: Vec<&str> = final_path.split('/').collect();
        if candidate_parts.len() != final_parts.len() {
            return None;
        }
        match self {
            Self::Folder => None,
            Self::Path | Self::Music(_) => respell_path(written, &candidate_parts, &final_parts, None),
            Self::CharacterName => respell_character(written, &candidate_parts, &final_parts),
            Self::CharacterArchive => respell_character_archive(&candidate_parts, &final_parts),
        }
    }

    /// Whether a path written this way is written again even when it names its file exactly:
    /// a character written as an archive is read from the folder the archive is unpacked into.
    /// Music is looked at whenever it is found, since it may be found where retro-mugen doesn't
    /// read it; it is left as written when it is found where retro-mugen reads it.
    pub fn always_respelled(self) -> bool {
        matches!(self, Self::CharacterArchive | Self::Music(_))
    }

    /// How the path is written once it is spelled again.
    pub fn after_respelling(self) -> Self {
        match self {
            Self::CharacterArchive => Self::CharacterName,
            Self::Music(_) => Self::Path,
            form => form,
        }
    }
}

/// The path from `folder` to `path`, both from the content folder, going up with `..` as far
/// as they differ.
fn relative_path(folder: &str, path: &str) -> String {
    let folder_parts: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    let path_parts: Vec<&str> = path.split('/').collect();
    let shared = folder_parts
        .iter()
        .zip(&path_parts)
        .take_while(|(folder_part, path_part)| folder_part == path_part)
        .count();
    let mut parts = vec![".."; folder_parts.len() - shared];
    parts.extend(&path_parts[shared..]);
    parts.join("/")
}

/// Spells a character written as an archive again as the path of its unpacked definition inside
/// `chars`, which the select list reads as written: `suave.zip/suave.def`. The search adds
/// `chars`, so its spelling can't change.
fn respell_character_archive(candidate_parts: &[&str], final_parts: &[&str]) -> Option<String> {
    let (characters_folder, _) = candidate_parts.split_first()?;
    let (final_characters_folder, inside_characters) = final_parts.split_first()?;
    if characters_folder != final_characters_folder || inside_characters.is_empty() {
        return None;
    }
    Some(inside_characters.join("/"))
}

/// Spells the parts of `written` again from `final_parts`. The written parts that survive are
/// the last ones of the candidate; the ones before them come from the search and must already be
/// right. `added_extension` is the extension the search added to the last part, if it did.
fn respell_path(
    written: &str,
    candidate_parts: &[&str],
    final_parts: &[&str],
    added_extension: Option<&str>,
) -> Option<String> {
    let parts = surviving_parts(written);
    let searched = candidate_parts.len().checked_sub(parts.len())?;
    if candidate_parts[..searched] != final_parts[..searched] {
        return None;
    }
    let mut respelled = written.to_string();
    for (index, part) in parts.iter().enumerate().rev() {
        let position = searched + index;
        let is_last = index + 1 == parts.len();
        let mut candidate_part = candidate_parts[position].to_string();
        let mut final_part = final_parts[position].to_string();
        if let Some(extension) = added_extension.filter(|_| is_last) {
            candidate_part = candidate_part.strip_suffix(extension)?.to_string();
            // Without the extension it was written without, when the final name keeps it as the
            // search adds it; else in full, which the search then leaves as it is.
            if let Some(stem) = final_part.strip_suffix(extension) {
                final_part = stem.to_string();
            }
        }
        if !part.text.eq_ignore_ascii_case(&candidate_part) {
            return None;
        }
        respelled.replace_range(part.span.start..part.span.end, &final_part);
    }
    Some(respelled)
}

/// Spells a select list character again: the search makes `chars/<name>/<name>.def` of a bare
/// name, and adds `.def` to a path inside `chars` without it.
fn respell_character(written: &str, candidate_parts: &[&str], final_parts: &[&str]) -> Option<String> {
    if !written.contains(SEPARATORS) {
        let [characters_folder, _, _] = candidate_parts else {
            return None;
        };
        let [final_characters_folder, folder, file] = final_parts else {
            return None;
        };
        if characters_folder != final_characters_folder {
            return None;
        }
        // Still a bare name when the folder and the file agree; else the folder and the file.
        return Some(match file.strip_suffix(DEFINITION_EXTENSION) {
            Some(stem) if stem == *folder => folder.to_string(),
            _ => format!("{folder}/{file}"),
        });
    }
    let has_extension = written.rsplit(SEPARATORS).next().is_some_and(|file| {
        file.len() > DEFINITION_EXTENSION.len() && file.to_ascii_lowercase().ends_with(DEFINITION_EXTENSION)
    });
    let added_extension = (!has_extension).then_some(DEFINITION_EXTENSION);
    respell_path(written, candidate_parts, final_parts, added_extension)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_written_parts_are_spelled_again() {
        let path = WrittenForm::Path;
        assert_eq!(
            path.respelled("Sound\\Title.MP3", "data/Sound/Title.MP3", "data/sound/title.mp3", ""),
            Some("sound\\title.mp3".to_string())
        );
        assert_eq!(
            path.respelled("../Fonts/./A.fnt", "data/Fonts/A.fnt", "data/fonts/a.fnt", ""),
            Some("../fonts/./a.fnt".to_string())
        );
        assert_eq!(
            path.respelled("a.fnt", "Data/a.fnt", "data/a.fnt", ""),
            None,
            "a searched part can't be rewritten"
        );
        let character = WrittenForm::CharacterName;
        assert_eq!(
            character.respelled("Hero", "chars/Hero/Hero.def", "chars/hero/hero.def", ""),
            Some("hero".to_string())
        );
        assert_eq!(
            character.respelled("Hero", "chars/Hero/Hero.def", "chars/hero/Hero.def", ""),
            Some("hero/Hero.def".to_string())
        );
        assert_eq!(
            character.respelled("Hero\\Hero", "chars/Hero/Hero.def", "chars/hero/hero.def", ""),
            Some("hero\\hero".to_string())
        );
        let archive = WrittenForm::CharacterArchive;
        assert_eq!(
            archive.respelled("Hero.zip", "chars/Hero.zip/Hero.def", "chars/Hero.zip/hero.def", ""),
            Some("Hero.zip/hero.def".to_string())
        );
    }
}
