//! [`FileKind`]: the kinds of game file that name other files, each read by its own
//! [`ReferenceReader`].

use crate::references::character_references::CharacterReferences;
use crate::references::configuration_references::ConfigurationReferences;
use crate::references::fight_screen_references::FightScreenReferences;
use crate::references::font_references::FontReferences;
use crate::references::motif_references::MotifReferences;
use crate::references::select_list_references::SelectListReferences;
use crate::references::stage_references::StageReferences;
use crate::references::storyboard_references::StoryboardReferences;
use crate::references::ReferenceList;

/// What a reader of one kind of file does: add every file path the file writes, by where it
/// appears, never by what a value looks like.
pub trait ReferenceReader {
    fn read(&self, references: &mut ReferenceList);
}

/// A kind of file whose references are followed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FileKind {
    /// `data/mugen.cfg`.
    Configuration,
    /// A motif's `system.def`.
    Motif,
    /// `select.def`.
    SelectList,
    /// `fight.def`.
    FightScreen,
    Storyboard,
    /// A character's `.def`.
    Character,
    /// A stage's `.def`.
    Stage,
    /// A font: an FNT v2 `.def` names its glyphs; other fonts name nothing.
    Font,
}

impl FileKind {
    pub fn read(self, references: &mut ReferenceList) {
        match self {
            Self::Configuration => ConfigurationReferences.read(references),
            Self::Motif => MotifReferences.read(references),
            Self::SelectList => SelectListReferences.read(references),
            Self::FightScreen => FightScreenReferences.read(references),
            Self::Storyboard => StoryboardReferences.read(references),
            Self::Character => CharacterReferences.read(references),
            Self::Stage => StageReferences.read(references),
            Self::Font => FontReferences.read(references),
        }
    }
}
