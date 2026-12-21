//! [`TrueTypeFont`]: an FNT v2 font whose glyphs come from a TrueType file.
//!
//! The file's outlines are drawn by whatever shows the text. This crate keeps
//! what M.U.G.E.N adds around them: the size the font opens at, the line
//! spacing, the offset, and whether edges are smooth.

use mugen_file_system::FileBytes;
use mugen_geometry::{IVec2, Size};

use crate::{FontVersion2Definition, FontVersion2Kind};

/// A TrueType font as a M.U.G.E.N font definition describes it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TrueTypeFont {
    /// `height` is the size the font opens at, in font pixels (its em size), after a
    /// motif's `fontN.height`.
    pub size: Size,
    /// Only `y` is used: the room between lines. Letters are spaced as the file says.
    pub spacing: IVec2,
    /// Moves every line. Positive `y` moves down.
    pub offset: IVec2,
    /// `blend = 1`: smooth edges. `blend = 0`: each pixel fully drawn or not at all.
    pub smooth: bool,
    /// Where its outlines come from.
    pub file: TrueTypeFile,
}

/// Where a TrueType font's outlines come from. Kept apart so a message about a font says what
/// happened to it: a file the content lacks isn't a font the host chose to write with.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum TrueTypeFile {
    /// The file a definition names, as the content has it. `name` is for messages.
    Read { name: String, bytes: FileBytes },
    /// The file a definition names, which the content doesn't have: its text is drawn with a
    /// font of the host's own.
    Missing { name: String },
    /// No file: the host writes this text with the program's own font on purpose, one that content
    /// can't name.
    HostFont,
}

impl TrueTypeFile {
    /// The file a definition names, read when `bytes` is there.
    pub fn named(name: &str, bytes: Option<FileBytes>) -> Self {
        let name = name.to_string();
        match bytes {
            Some(bytes) => Self::Read { name, bytes },
            None => Self::Missing { name },
        }
    }
}

impl TrueTypeFont {
    /// The font a TrueType definition describes, drawn from `file`. Absent for a
    /// bitmap definition.
    pub fn new(definition: &FontVersion2Definition, file: Option<FileBytes>) -> Option<Self> {
        let FontVersion2Kind::TrueType { font_file, smooth } = &definition.kind else {
            return None;
        };
        Some(Self {
            size: definition.size,
            spacing: definition.spacing,
            offset: definition.offset,
            smooth: *smooth,
            file: TrueTypeFile::named(font_file, file),
        })
    }
}
