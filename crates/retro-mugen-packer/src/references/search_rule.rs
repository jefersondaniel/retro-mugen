//! [`SearchRule`]: where a written path is looked for, which depends on where it is written. The
//! candidates come from the rules the game's own loaders follow, called rather than copied.

use mugen_config::Config;
use mugen_file_system::{join, normalize, parent_folder, ContentPath};
use mugen_screens::{SelectFile, StoryboardDefinition};
use mugen_stages::StageDefinition;
use mugen_text::{TextFile, NO_LANGUAGE};

use crate::character_archive_name::CharacterArchiveName;

/// The folders a search starts from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SearchFolders<'a> {
    /// The path of the file the reference is written in; empty for the engine's own.
    pub source: &'a str,
    /// The motif's folder, where several kinds of file are looked for after their own.
    pub motif_folder: &'a str,
}

/// How a written path becomes the paths it may name, in the order they are tried.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SearchRule {
    /// From the content folder only: select list entries and their music, `StartStage`, and the
    /// engine's own files.
    Root,
    /// Music a motif or a stage names, searched for as the game searches for it
    /// ([`music_candidates`]). retro-mugen reads it from the content folder, so music found
    /// elsewhere is written again as its path from there ([`crate::references::MusicBase`]).
    MusicFromRoot,
    /// A storyboard's music, searched for as the game searches for it ([`music_candidates`]).
    /// retro-mugen reads it from the storyboard's folder, so music found elsewhere is written
    /// again as its path from there.
    MusicFromFileFolder,
    /// `mugen.cfg`'s `motif`, then `data/system.def` when it is missing, as the motif loader
    /// tries them.
    MotifChoice,
    /// [`ContentPath::Motif`] from the file's folder: what a motif's `[Files]` and a character's
    /// `[Files]` name, but for its constants and state files, and a motif's background sprites.
    FileFolderThenRoot,
    /// [`ContentPath::Font`] from the file's folder: a motif's fonts.
    FontFolderThenRoot,
    /// [`ContentPath::Beside`]: what `fight.def` names.
    Beside,
    /// [`ContentPath::CommonStates`]: a character's `stcommon`, constants and state files.
    CommonStates,
    /// [`ContentPath::FontBeside`]: the fonts `fight.def` names.
    FontBeside,
    /// The file's folder only: what a storyboard names, and an FNT v2 font's glyphs.
    FileFolder,
    /// A storyboard's fonts: [`StoryboardDefinition::font_candidates`].
    StoryboardFont,
    /// A storyboard's sound file: [`StoryboardDefinition::sound_candidates`].
    StoryboardSound,
    /// A character's intro and ending: its folder, then the motif's search
    /// ([`mugen_screens::SelectCharacter::storyboard_candidates`]).
    CharacterStoryboard,
    /// A stage's `[BGdef] spr`: [`StageDefinition::sprite_candidates`].
    StageSprites,
    /// A character in the select list, `kfm` being `chars/kfm/kfm.def`, as [`SelectFile`]
    /// reads it.
    SelectCharacter,
    /// A select list character written as an archive, `suave.zip` being
    /// `chars/suave.zip/suave.def`, or `chars/suave.zip/suave/suave.def` when that is missing,
    /// once the archive is unpacked into the folder of its own name ([`CharacterArchiveName`]).
    CharacterArchive,
}

impl SearchRule {
    /// The paths `written` may name, in the order the game tries them, without duplicates.
    pub fn candidates(self, written: &str, folders: SearchFolders) -> Vec<String> {
        let folder = parent_folder(folders.source);
        let motif_folder = folders.motif_folder;
        match self {
            Self::Root => vec![normalize(written)],
            Self::MusicFromRoot | Self::MusicFromFileFolder => music_candidates(folder, written),
            Self::MotifChoice => {
                let mut candidates = vec![normalize(written)];
                if !candidates.iter().any(|candidate| candidate == Config::FALLBACK_MOTIF) {
                    candidates.push(Config::FALLBACK_MOTIF.to_string());
                }
                candidates
            }
            Self::FileFolderThenRoot => ContentPath::Motif { motif_folder: folder }.candidates(written),
            Self::FontFolderThenRoot => ContentPath::Font { motif_folder: folder }.candidates(written),
            Self::Beside => ContentPath::Beside { folder, motif_folder }.candidates(written),
            Self::CommonStates => ContentPath::CommonStates { folder, motif_folder }.candidates(written),
            Self::FontBeside => ContentPath::FontBeside { folder, motif_folder }.candidates(written),
            Self::FileFolder => ContentPath::Folder { folder }.candidates(written),
            Self::StoryboardFont => StoryboardDefinition::from_text(folders.source, &TextFile::default(), NO_LANGUAGE)
                .font_candidates(written),
            Self::StoryboardSound => StoryboardDefinition::from_text(folders.source, &TextFile::default(), NO_LANGUAGE)
                .sound_candidates(written),
            Self::CharacterStoryboard => character_storyboard_candidates(folder, motif_folder, written),
            Self::StageSprites => {
                // The stage's own rule, run on a stage that names only this sprite file.
                let stage = TextFile::parse(&format!("[BGdef]\nspr = {written}\n"));
                StageDefinition::from_text(folders.source, &stage, NO_LANGUAGE).sprite_candidates()
            }
            Self::SelectCharacter => {
                // The select list's own reading, of a list with only this character.
                let list = TextFile::parse(&format!("[Characters]\n{written}\n"));
                SelectFile::from_text(&list, NO_LANGUAGE)
                    .character_lines()
                    .map(|line| line.definition_path.clone())
                    .collect()
            }
            Self::CharacterArchive => CharacterArchiveName::parse(written)
                .map(|name| name.definition_paths())
                .unwrap_or_default(),
        }
    }

    /// Where a path is searched for once it is spelled again: a character written as an archive
    /// becomes a select list character.
    pub fn after_respelling(self) -> Self {
        match self {
            Self::CharacterArchive => Self::SelectCharacter,
            Self::MusicFromRoot => Self::Root,
            Self::MusicFromFileFolder => Self::FileFolder,
            rule => rule,
        }
    }
}

/// The folder music is also looked for in, inside each place it is searched for.
const MUSIC_FOLDER: &str = "sound";

/// Where the game looks for music written `written` in a file in `folder`, in order: that
/// folder, the content folder, then `data/`, each before its `sound/` folder, which a path
/// written from `sound/` isn't looked for in again. Follows Ikemen-GO, which searches for every
/// music file this way (`SearchFile` with the file's folder, `""` and `data/`, and `sound/`);
/// the M.U.G.E.N 1.1 documentation doesn't say where music is looked for. retro-mugen reads music
/// from one place, so a game can be served on the web without asking for each place in turn: the
/// import searches as the game does and writes the music again where retro-mugen reads it.
fn music_candidates(folder: &str, written: &str) -> Vec<String> {
    let from_music_folder = normalize(written)
        .to_ascii_lowercase()
        .starts_with(&format!("{MUSIC_FOLDER}/"));
    let mut candidates: Vec<String> = Vec::new();
    for place in [folder, "", "data"] {
        let mut paths = vec![join(place, written)];
        if !from_music_folder {
            paths.push(join(place, &join(MUSIC_FOLDER, written)));
        }
        for path in paths {
            if !candidates.contains(&path) {
                candidates.push(path);
            }
        }
    }
    candidates
}

/// What [`mugen_screens::SelectCharacter::storyboard_candidates`] tries for a character in
/// `folder`, with the motif's candidates it is given ([`mugen_screens::MotifFile::file_candidates`]).
/// A `SelectCharacter` can only be had from a whole character, so its two steps are taken here;
/// a test holds them to the original.
fn character_storyboard_candidates(folder: &str, motif_folder: &str, written: &str) -> Vec<String> {
    let mut candidates = ContentPath::Folder { folder }.candidates(written);
    for candidate in (ContentPath::Motif { motif_folder }).candidates(written) {
        if !candidates.contains(&candidate) {
            candidates.push(candidate);
        }
    }
    candidates
}

#[cfg(test)]
mod tests {
    use mugen_screens::{MotifFile, SelectCharacter};

    use super::*;

    #[test]
    fn a_characters_storyboards_are_searched_as_the_select_screen_searches_them() {
        let character = TextFile::parse("[Files]\nsprite = hero.sff\n[Arcade]\nending.storyboard = end/end.def\n");
        let character = SelectCharacter::from_text("chars/hero/hero.def", &character, NO_LANGUAGE).unwrap();
        let motif = MotifFile::from_text("data/skin/system.def", &TextFile::default(), NO_LANGUAGE);
        let folders = SearchFolders {
            source: "chars/hero/hero.def",
            motif_folder: "data/skin",
        };
        assert_eq!(
            SearchRule::CharacterStoryboard.candidates("end/end.def", folders),
            character.storyboard_candidates("end/end.def", motif.file_candidates("end/end.def"))
        );
    }

    #[test]
    fn music_is_searched_for_beside_its_file_then_at_the_root_then_in_data_each_with_sound() {
        let folders = SearchFolders {
            source: "stages/bridge/bridge.def",
            motif_folder: "data",
        };
        assert_eq!(
            SearchRule::MusicFromRoot.candidates("bridge.mp3", folders),
            [
                "stages/bridge/bridge.mp3",
                "stages/bridge/sound/bridge.mp3",
                "bridge.mp3",
                "sound/bridge.mp3",
                "data/bridge.mp3",
                "data/sound/bridge.mp3",
            ]
        );
        assert_eq!(
            SearchRule::MusicFromFileFolder.candidates("Sound\\bridge.mp3", folders),
            [
                "stages/bridge/Sound/bridge.mp3",
                "Sound/bridge.mp3",
                "data/Sound/bridge.mp3"
            ]
        );
    }

    #[test]
    fn a_select_list_character_is_found_by_its_shorthand() {
        let folders = SearchFolders {
            source: "data/select.def",
            motif_folder: "data",
        };
        assert_eq!(
            SearchRule::SelectCharacter.candidates("Hero", folders),
            ["chars/Hero/Hero.def"]
        );
        // Follows Ikemen-GO: a stage's sprite file is looked for in the stage's folder, then from
        // the content root, then in data/.
        assert_eq!(
            SearchRule::StageSprites.candidates(
                "stages/city.sff",
                SearchFolders {
                    source: "stages/city.def",
                    motif_folder: "data"
                }
            ),
            ["stages/stages/city.sff", "stages/city.sff", "data/stages/city.sff"]
        );
    }
}
