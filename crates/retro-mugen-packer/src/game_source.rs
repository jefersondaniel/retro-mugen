//! [`GameSource`]: what the import reads a game from, a folder or an archive, and what every kind
//! of input has to say: its [`SourceListing`] and, when asked, the bytes of its files.

use std::collections::HashSet;
use std::fmt;
use std::io::{self, Write};

use crate::entry_name::{EntryName, RefusedName};

/// A file of the input, as its source numbers them: an archive's entry number, or a place in a
/// folder's walk.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct SourceFileId(pub usize);

/// Whether a listed entry is a file or a folder.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ListedKind {
    /// A file of `size` bytes, as the input declares it.
    File {
        size: u64,
    },
    Folder,
}

/// An entry of the input that may be copied.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ListedEntry {
    pub id: SourceFileId,
    pub name: EntryName,
    pub kind: ListedKind,
}

/// An entry the input holds that is never copied, and why.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SkippedEntry {
    /// The name as the input writes it.
    pub name: String,
    pub reason: SkipReason,
}

/// Why an entry of the input is left out before anything is read from it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SkipReason {
    RefusedName(RefusedName),
    /// Its name can't be read as text.
    NameNotUnicode,
    /// A symbolic link, a hard link or a Windows reparse point: never followed.
    Link,
    /// A device, a pipe or a socket.
    SpecialFile,
    /// Its contents are encrypted.
    Encrypted,
    /// Another entry has the same name; the first is kept.
    SameNameTwice,
    /// A file and a folder have the same name; the first is kept.
    FileAndFolderShareName,
}

impl fmt::Display for SkipReason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RefusedName(refused) => refused.fmt(formatter),
            Self::NameNotUnicode => formatter.write_str("its name can't be read as text"),
            Self::Link => formatter.write_str("a link, which is never followed"),
            Self::SpecialFile => formatter.write_str("a device, a pipe or a socket"),
            Self::Encrypted => formatter.write_str("its contents are encrypted"),
            Self::SameNameTwice => formatter.write_str("another entry has the same name"),
            Self::FileAndFolderShareName => formatter.write_str("a file and a folder have this name"),
        }
    }
}

/// What the input holds, read before any file is.
#[derive(Clone, Debug, Default)]
pub struct SourceListing {
    pub entries: Vec<ListedEntry>,
    pub skipped: Vec<SkippedEntry>,
    /// The archive's own size, which its unpacked size is compared with; `None` for a folder.
    pub packed_bytes: Option<u64>,
    /// Every entry the input stores, counted before any is left out or found twice.
    pub members: u64,
    /// The bytes its decoders make to give every listed file, when that is more than the listed
    /// files hold: a solid archive unpacks the entries left out among them too. Zero when only
    /// the listed files are unpacked.
    pub decoded_bytes: u64,
    names: HashSet<EntryName>,
}

impl SourceListing {
    /// The listing of an archive of `packed_bytes`.
    pub fn of_archive(packed_bytes: u64) -> Self {
        Self {
            packed_bytes: Some(packed_bytes),
            ..Self::default()
        }
    }

    /// Lists the entry the input names `written`, unless its name is refused or another entry
    /// already has it.
    pub fn add(&mut self, id: SourceFileId, written: &str, kind: ListedKind) {
        self.members += 1;
        let name = match EntryName::parse(written) {
            Ok(name) => name,
            // A folder entry such as `./` names nothing to copy.
            Err(RefusedName::Empty) if kind == ListedKind::Folder => return,
            Err(refused) => return self.leave_out(written, SkipReason::RefusedName(refused)),
        };
        if !self.names.insert(name.clone()) {
            if kind != ListedKind::Folder {
                self.leave_out(written, SkipReason::SameNameTwice);
            }
            return;
        }
        self.entries.push(ListedEntry { id, name, kind });
    }

    /// Lists the entry the input names `written` as skipped, for `reason`.
    pub fn skip(&mut self, written: &str, reason: SkipReason) {
        self.members += 1;
        self.leave_out(written, reason);
    }

    /// Records why an entry already counted is left out.
    fn leave_out(&mut self, written: &str, reason: SkipReason) {
        self.skipped.push(SkippedEntry {
            name: written.to_string(),
            reason,
        });
    }

    /// The bytes unpacking the input takes: what its files declare, or what its decoders make
    /// when that is more.
    pub fn unpacked_bytes(&self) -> u64 {
        self.declared_bytes().max(self.decoded_bytes)
    }

    /// The bytes its files declare, together.
    pub fn declared_bytes(&self) -> u64 {
        self.entries
            .iter()
            .map(|entry| match entry.kind {
                ListedKind::File { size } => size,
                ListedKind::Folder => 0,
            })
            .fold(0, u64::saturating_add)
    }
}

/// Where the files a source sends go: which ones are wanted, and the writer each is written to.
pub trait FileDestination {
    fn wants(&self, id: SourceFileId) -> bool;
    fn open(&mut self, id: SourceFileId) -> io::Result<Box<dyn Write>>;
}

/// A game to import, as a folder or an archive presents it.
pub trait GameSource {
    fn listing(&self) -> &SourceListing;

    /// Writes each file `destination` wants to the writer it opens for it. Files nobody wants
    /// aren't read, where the format lets them be passed over.
    fn send_files(&mut self, destination: &mut dyn FileDestination) -> Result<(), SourceError>;
}

/// Why the input can't be read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SourceError(pub String);

impl fmt::Display for SourceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl From<io::Error> for SourceError {
    fn from(error: io::Error) -> Self {
        Self(error.to_string())
    }
}
