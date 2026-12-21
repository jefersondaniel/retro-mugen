//! [`CharacterArchiveName`]: a select list character written as an archive in `chars/`,
//! `suave.zip` or `suave.zip:newsuave.def`, and where its definition is once the archive is
//! unpacked in its own place.
//!
//! The select list documents the zip form: `zipname.zip:defname.def` names a definition inside
//! the archive, and `suave.zip` alone names `suave.def` inside `suave.zip`. Follows Ikemen-GO
//! for an archive that holds the character's whole folder: when `suave.def` isn't there,
//! `suave.zip` alone names `suave/suave.def` inside it.
//!
//! retro-mugen reads characters from folders only, so the import unpacks such an archive into a
//! folder with the archive's own name, `chars/suave.zip/`, and writes the row as a path to its
//! definition. Only `.zip` is an archive here, as in M.U.G.E.N and Ikemen-GO; a `.rar` or `.7z`
//! row is left as written.

use mugen_file_system::normalize;

/// The extension of the only archive a select list row may name.
const ARCHIVE_EXTENSION: &str = ".zip";
/// What separates the archive from the definition it names inside it.
const DEFINITION_SEPARATOR: char = ':';
/// The extension of a character's definition.
const DEFINITION_EXTENSION: &str = ".def";
/// The folder the select list reads characters from.
const CHARACTERS_FOLDER: &str = "chars";

/// A select list character written as an archive.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CharacterArchiveName {
    /// The archive's path inside `chars/`, as written.
    pub archive: String,
    /// The paths the definition may have inside the archive, in the order they are tried: the
    /// one written after `:`, or the archive's name with `.def` for its extension, then the same
    /// file in a folder of the archive's name.
    pub definitions: Vec<String>,
}

impl CharacterArchiveName {
    /// The archive and definition `written` names, when it names a `.zip` archive.
    pub fn parse(written: &str) -> Option<Self> {
        let written = written.trim();
        let (archive, definition) = match written.split_once(DEFINITION_SEPARATOR) {
            Some((archive, definition)) => (archive.trim(), Some(definition.trim())),
            None => (written, None),
        };
        if !archive.to_ascii_lowercase().ends_with(ARCHIVE_EXTENSION) {
            return None;
        }
        // Our own rule: an archive outside `chars/`, written with `..`, isn't unpacked; the
        // select list places them in `chars/`.
        let inside_characters = normalize(&format!("{CHARACTERS_FOLDER}/{archive}"))
            .strip_prefix(CHARACTERS_FOLDER)
            .is_some_and(|rest| rest.starts_with('/'));
        if !inside_characters {
            return None;
        }
        let definitions = match definition {
            Some("") => return None,
            Some(definition) => vec![definition.to_string()],
            None => {
                let file = archive.rsplit(['/', '\\']).next().unwrap_or(archive);
                let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
                let definition = format!("{stem}{DEFINITION_EXTENSION}");
                let in_a_folder = format!("{stem}/{definition}");
                vec![definition, in_a_folder]
            }
        };
        Some(Self {
            archive: archive.to_string(),
            definitions,
        })
    }

    /// The archive's path from the content folder.
    pub fn archive_path(&self) -> String {
        normalize(&format!("{CHARACTERS_FOLDER}/{}", self.archive))
    }

    /// The paths the definition may have from the content folder once the archive is unpacked
    /// into the folder of its own name, in the order they are tried.
    pub fn definition_paths(&self) -> Vec<String> {
        let unpacked = |definition| normalize(&format!("{CHARACTERS_FOLDER}/{}/{definition}", self.archive));
        self.definitions.iter().map(unpacked).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_archive_alone_names_the_definition_of_its_own_name_then_the_one_in_a_folder_of_it() {
        let name = CharacterArchiveName::parse("Suave.ZIP").unwrap();
        assert_eq!(name.archive_path(), "chars/Suave.ZIP");
        assert_eq!(
            name.definition_paths(),
            ["chars/Suave.ZIP/Suave.def", "chars/Suave.ZIP/Suave/Suave.def"]
        );
    }

    #[test]
    fn a_definition_after_the_colon_is_read_inside_the_archive() {
        let name = CharacterArchiveName::parse("suave.zip:newsuave.def").unwrap();
        assert_eq!(name.definition_paths(), ["chars/suave.zip/newsuave.def"]);
        let name = CharacterArchiveName::parse("pack/hero.zip : alt\\hero.def").unwrap();
        assert_eq!(name.definition_paths(), ["chars/pack/hero.zip/alt/hero.def"]);
    }

    #[test]
    fn other_names_are_no_archive() {
        assert_eq!(CharacterArchiveName::parse("kfm"), None);
        assert_eq!(CharacterArchiveName::parse("kfm/kfm.def"), None);
        assert_eq!(CharacterArchiveName::parse("suave.zip:"), None);
        assert_eq!(CharacterArchiveName::parse("notes.txt:suave.def"), None);
        assert_eq!(CharacterArchiveName::parse("../stuff/suave.zip"), None);
        assert_eq!(CharacterArchiveName::parse("suave.rar"), None);
        assert_eq!(CharacterArchiveName::parse("suave.7z:suave.def"), None);
    }
}
