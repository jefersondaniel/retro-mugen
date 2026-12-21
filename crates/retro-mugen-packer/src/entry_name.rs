//! [`EntryName`]: where a file or folder of the input is, split into its parts, and
//! [`RefusedName`]: why a name is refused.

use std::fmt;

/// What separates the parts of a name. Archives made on Windows write `\`, others `/`, and some
/// write both in one name.
const SEPARATORS: [char; 2] = ['/', '\\'];

/// What Windows reads as the end of a drive letter (`C:`) or the start of a file's stream
/// (`name:stream`), so no part of a name may hold it.
const DRIVE_SEPARATOR: char = ':';

/// Where an entry is, from the top of the input: its parts, each a plain name, with `.` and
/// empty parts left out.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct EntryName {
    parts: Vec<String>,
}

/// Why an entry's name is refused: it would be written outside the output folder, or it can't
/// be a name at all.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RefusedName {
    /// It holds a NUL character.
    Nul,
    /// It starts at the top of a disk, `/` or `\`.
    Absolute,
    /// A part holds `:`, as a drive letter (`C:`) or a Windows stream does.
    DriveLetter,
    /// A part is `..`, which climbs to the folder above.
    ParentFolder,
    /// Nothing is left of it, as of `./`.
    Empty,
}

impl EntryName {
    /// Reads a name as an archive or a folder listing writes it.
    pub fn parse(written: &str) -> Result<Self, RefusedName> {
        if written.contains('\0') {
            return Err(RefusedName::Nul);
        }
        if written.starts_with(SEPARATORS) {
            return Err(RefusedName::Absolute);
        }
        let mut parts: Vec<String> = Vec::new();
        for part in written.split(SEPARATORS) {
            match part {
                "" | "." => {}
                ".." => return Err(RefusedName::ParentFolder),
                part if part.contains(DRIVE_SEPARATOR) => return Err(RefusedName::DriveLetter),
                part => parts.push(part.to_string()),
            }
        }
        if parts.is_empty() {
            return Err(RefusedName::Empty);
        }
        Ok(Self { parts })
    }

    pub fn parts(&self) -> &[String] {
        &self.parts
    }
}

impl fmt::Display for EntryName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.parts.join("/"))
    }
}

impl fmt::Display for RefusedName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Nul => "its name holds a NUL character",
            Self::Absolute => "its name starts at the top of a disk",
            Self::DriveLetter => "a part of its name holds `:`, as a drive letter does",
            Self::ParentFolder => "its name climbs to the folder above with `..`",
            Self::Empty => "its name is empty",
        })
    }
}
