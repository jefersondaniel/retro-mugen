//! [`UnixFileType`]: what a Unix mode, as archives made on Unix keep it, says an entry is.

/// The bits of a Unix mode that hold the file's type (`S_IFMT` of POSIX `<sys/stat.h>`).
const FILE_TYPE_BITS: u32 = 0o170_000;
/// `S_IFREG`: a regular file.
const REGULAR_FILE: u32 = 0o100_000;
/// `S_IFDIR`: a folder.
const FOLDER: u32 = 0o040_000;
/// `S_IFLNK`: a symbolic link.
const SYMBOLIC_LINK: u32 = 0o120_000;

/// What an entry is, by its Unix mode.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UnixFileType {
    RegularFile,
    Folder,
    SymbolicLink,
    /// A device, a pipe or a socket.
    Special,
    /// The mode keeps no type, as when only permissions were written.
    Unknown,
}

impl UnixFileType {
    pub fn of(mode: u32) -> Self {
        match mode & FILE_TYPE_BITS {
            0 => Self::Unknown,
            REGULAR_FILE => Self::RegularFile,
            FOLDER => Self::Folder,
            SYMBOLIC_LINK => Self::SymbolicLink,
            _ => Self::Special,
        }
    }
}
