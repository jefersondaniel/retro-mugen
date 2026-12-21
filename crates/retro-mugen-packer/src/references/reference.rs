//! [`Reference`]: a file path a game writes in one of its files, or one the engine reads on its
//! own, with where it is searched for.

use std::fmt;

use crate::content_tree::NodeId;
use crate::references::{FileKind, SearchRule, WrittenForm};

/// What the file a reference names is to the game.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum ReferenceKind {
    Configuration,
    Motif,
    SelectList,
    FightScreen,
    Storyboard,
    Character,
    Stage,
    Font,
    /// The sprites or TrueType file an FNT v2 font draws with.
    FontGlyphs,
    Sprites,
    Sounds,
    Animations,
    Constants,
    Commands,
    States,
    CommonStates,
    Palette,
    Music,
}

impl ReferenceKind {
    /// The kind of file whose own references are followed, when the file is one that names others.
    pub fn followed(self) -> Option<FileKind> {
        match self {
            Self::Configuration => Some(FileKind::Configuration),
            Self::Motif => Some(FileKind::Motif),
            Self::SelectList => Some(FileKind::SelectList),
            Self::FightScreen => Some(FileKind::FightScreen),
            Self::Storyboard => Some(FileKind::Storyboard),
            Self::Character => Some(FileKind::Character),
            Self::Stage => Some(FileKind::Stage),
            Self::Font => Some(FileKind::Font),
            Self::FontGlyphs
            | Self::Sprites
            | Self::Sounds
            | Self::Animations
            | Self::Constants
            | Self::Commands
            | Self::States
            | Self::CommonStates
            | Self::Palette
            | Self::Music => None,
        }
    }
}

impl fmt::Display for ReferenceKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Configuration => "configuration",
            Self::Motif => "motif",
            Self::SelectList => "select list",
            Self::FightScreen => "fight screen",
            Self::Storyboard => "storyboard",
            Self::Character => "character",
            Self::Stage => "stage",
            Self::Font => "font",
            Self::FontGlyphs => "font glyphs",
            Self::Sprites => "sprites",
            Self::Sounds => "sounds",
            Self::Animations => "animations",
            Self::Constants => "constants",
            Self::Commands => "commands",
            Self::States => "states",
            Self::CommonStates => "common states",
            Self::Palette => "palette",
            Self::Music => "music",
        })
    }
}

/// Bytes of a line, from `start` to before `end`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct ByteSpan {
    pub start: usize,
    pub end: usize,
}

/// Where a reference is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReferencePlace {
    /// Nowhere: the engine reads the file on its own, as it reads `data/mugen.cfg`.
    Engine,
    /// On `line` of `file`. `span` is where its path is on that line, `None` when the text
    /// read isn't the line's bytes (text that isn't UTF-8), so it can't be rewritten.
    Line {
        file: NodeId,
        line: u32,
        span: Option<ByteSpan>,
    },
}

/// Whether the game needs the file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Necessity {
    /// A missing file is a problem the report counts.
    Required,
    /// The engine does without it, as it does without a font of its own.
    Optional,
    /// Named only in the section of a language other than the one `mugen.cfg` runs the game in,
    /// `[ja.Files]`: read only when the player picks that language, so a missing one is reported
    /// apart from those the game always reads.
    OneLanguage,
}

/// A path to a file, as written.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Reference {
    pub place: ReferencePlace,
    pub kind: ReferenceKind,
    /// The path as written, trimmed and without quotes.
    pub written: String,
    pub form: WrittenForm,
    pub rule: SearchRule,
    pub necessity: Necessity,
}
