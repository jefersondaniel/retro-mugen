//! The files a character's `.def` names: those of `[Files]`, state files among them whatever
//! their extension (`.txt` ones too), its palettes, and its arcade intro and ending.

use mugen_characters::PALETTE_COUNT;
use mugen_text::{strip_prefix_ignore_case, TextSection};

use crate::references::file_kind::ReferenceReader;
use crate::references::source_text::sections_in_every_language;
use crate::references::{ReferenceKind, ReferenceList, SearchRule};

/// The key of a character's first state file, which numbered ones such as `st1` follow.
const STATE_FILE_KEY: &str = "st";

/// `[Files]`: each key and what it names, looked for beside the character, then at the root
/// and in `data/` ([`mugen_characters::CharacterDefinition::candidates`]).
const FILES: [(&str, ReferenceKind); 4] = [
    ("sprite", ReferenceKind::Sprites),
    ("anim", ReferenceKind::Animations),
    ("cmd", ReferenceKind::Commands),
    ("sound", ReferenceKind::Sounds),
];

/// `[Files]`: the constants and the first state file, looked for as `stcommon` is: beside the
/// character, at the root, beside the motif, then in `data/` (the character loader's
/// `state_file_candidates`).
const STATE_FILES: [(&str, ReferenceKind); 2] = [
    ("cns", ReferenceKind::Constants),
    (STATE_FILE_KEY, ReferenceKind::States),
];

/// `[Arcade]`: the storyboards arcade mode plays for the character.
const STORYBOARD_KEYS: [&str; 2] = ["intro.storyboard", "ending.storyboard"];

pub struct CharacterReferences;

impl ReferenceReader for CharacterReferences {
    fn read(&self, references: &mut ReferenceList) {
        let text = &references.source.text;
        for files in sections_in_every_language(text, "Files") {
            for (key, kind) in FILES {
                references.key(files, key, kind, SearchRule::FileFolderThenRoot);
            }
            for (key, kind) in STATE_FILES {
                references.key(files, key, kind, SearchRule::CommonStates);
            }
            for key in numbered_state_file_keys(files) {
                references.key(files, &key, ReferenceKind::States, SearchRule::CommonStates);
            }
            // Beside the character, at the root, beside the motif, then in `data/` (the
            // character loader's `common_states_candidates`).
            references.key(files, "stcommon", ReferenceKind::CommonStates, SearchRule::CommonStates);
            for number in 1..=PALETTE_COUNT {
                references.key(
                    files,
                    &format!("pal{number}"),
                    ReferenceKind::Palette,
                    SearchRule::FileFolderThenRoot,
                );
            }
        }
        for arcade in sections_in_every_language(text, "Arcade") {
            for key in STORYBOARD_KEYS {
                references.key(arcade, key, ReferenceKind::Storyboard, SearchRule::CharacterStoryboard);
            }
        }
    }
}

/// The keys of `files` that name a state file besides `st`, as the character loader
/// ([`mugen_characters::CharacterFiles`]) reads them: `st` followed by digits alone, however
/// many, whatever the case, such as `st0`, `ST2` or `st100`. `st1a` names none. Each is followed
/// once, by its first line, as the loader reads a key written twice. Follows Ikemen-GO.
fn numbered_state_file_keys(files: &TextSection) -> Vec<String> {
    let mut keys: Vec<String> = Vec::new();
    for entry in files.entries() {
        if is_numbered_state_file_key(entry.key) && !keys.iter().any(|known| known.eq_ignore_ascii_case(entry.key)) {
            keys.push(entry.key.to_string());
        }
    }
    keys
}

/// Whether `key` is `st` followed by one digit or more.
fn is_numbered_state_file_key(key: &str) -> bool {
    strip_prefix_ignore_case(key, STATE_FILE_KEY)
        .is_some_and(|number| !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use mugen_characters::CharacterDefinition;
    use mugen_text::{TextFile, NO_LANGUAGE};

    use super::*;
    use crate::references::entry_line;

    /// `st`, numbered state files in several cases and orders, one written twice, one with no
    /// file, and keys that only look like theirs.
    const DEFINITION: &str = "\
[Files]
sprite = a.sff
anim = a.air
st12 = twelve.cns
ST2 = two.cns
stcommon = common1.cns
st = first.cns
st1a = not.cns
st2 = again.cns
st3 =
st100 = hundred.cns
st02 = zero-two.cns
st-1 = negative.cns
";

    #[test]
    fn st_followed_by_digits_alone_names_a_state_file() {
        for key in ["st0", "st1", "ST2", "St02", "st100"] {
            assert!(is_numbered_state_file_key(key), "{key}");
        }
        for key in ["st", "st1a", "st 1", "st-1", "st+1", "stcommon", "s1", "1st", ""] {
            assert!(!is_numbered_state_file_key(key), "{key}");
        }
    }

    #[test]
    fn the_state_files_followed_are_those_the_character_loader_reads() {
        let text = TextFile::parse(DEFINITION);
        let files = text.section("Files").unwrap();
        let keys = numbered_state_file_keys(files);
        assert_eq!(keys, ["st12", "ST2", "st3", "st100", "st02"], "each key once");
        let mut followed: Vec<&str> = std::iter::once(STATE_FILE_KEY.to_string())
            .chain(keys)
            .filter_map(|key| entry_line(files, &key).map(|(_, file)| file))
            .collect();
        let mut read = CharacterDefinition::from_text("chars/a/a.def", &text, NO_LANGUAGE)
            .unwrap()
            .files
            .states;
        followed.sort_unstable();
        read.sort_unstable();
        assert_eq!(followed, read);
    }
}
