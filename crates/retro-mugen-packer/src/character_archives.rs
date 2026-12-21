//! Characters the select list names as archives in `chars/` ([`CharacterArchiveName`]):
//! [`plan_import`] plans the import, and when the select list names such archives, unpacks each
//! into a folder of the archive's own name and plans again, reading the game through
//! [`UnpackedSource`], which lists the archives' files in place of the archives.
//!
//! An archive is held in memory while the import reads it, so together they are held to
//! [`MOST_HELD_ARCHIVE_BYTES`]. One that can't be read, or is over the limits, stays packed:
//! its row is then a missing file, and the report says why.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::io::{self, Cursor, Write};

use crate::archive_limits::{ArchiveLimits, BYTES_PER_MEGABYTE};
use crate::character_archive_name::CharacterArchiveName;
use crate::content_tree::{NodeKind, StoredSpelling};
use crate::game_source::{
    FileDestination, GameSource, ListedKind, SkippedEntry, SourceError, SourceFileId, SourceListing,
};
use crate::import_plan::{ImportPlan, Refusal};
use crate::memory_destination::MemoryDestination;
use crate::references::{reached, WrittenForm};
use crate::resolution::resolve;
use crate::source_format::SourceFormat;

/// The most bytes of character archives held in memory at once. A character's archive holds
/// some megabytes; this is room for hundreds of them.
pub const MOST_HELD_ARCHIVE_BYTES: u64 = 1024 * BYTES_PER_MEGABYTE;

/// What became of a character archive the select list names.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ArchiveUnpacking {
    /// The archive's path in the game folder, which is also the folder it is unpacked into.
    pub path: String,
    pub outcome: UnpackingOutcome,
}

/// Whether a character archive was unpacked.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum UnpackingOutcome {
    /// Unpacked, listing this many files; those the game names are copied.
    Unpacked { files: usize },
    /// Left packed, for this reason.
    LeftPacked(String),
}

impl fmt::Display for ArchiveUnpacking {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.outcome {
            UnpackingOutcome::Unpacked { files } => write!(formatter, "{}: {files} files listed", self.path),
            UnpackingOutcome::LeftPacked(why) => write!(formatter, "{}: {why}", self.path),
        }
    }
}

/// Plans the import of `source`, unpacking the character archives its select list names.
/// Returns the source to write the output from, the archives' files in place, and the plan.
pub fn plan_import(
    mut source: Box<dyn GameSource>,
    root: Option<&str>,
    limits: &ArchiveLimits,
) -> Result<(Box<dyn GameSource>, ImportPlan), Refusal> {
    let first = ImportPlan::make(&mut *source, root, limits)?;
    let archives = archives_named(&first);
    if archives.is_empty() {
        return Ok((source, first));
    }
    let unpacked = UnpackedSource::new(source, &archives, limits).map_err(Refusal::Unreadable)?;
    let unpackings = unpacked.unpackings.clone();
    let mut source: Box<dyn GameSource> = Box::new(unpacked);
    // The same game folder: an archive may hold a `data/mugen.cfg` of its own.
    let mut plan = ImportPlan::make(&mut *source, Some(&first.root), limits)?;
    plan.character_archives = unpackings;
    Ok((source, plan))
}

/// A character archive to unpack.
#[derive(Clone, PartialEq, Eq, Debug)]
struct NamedArchive {
    source: SourceFileId,
    size: u64,
    /// Its path in the game folder.
    game_path: String,
    /// Its path in the input, which the source lists it by.
    input_path: String,
}

/// The archives the select list names whose character isn't already there unpacked.
fn archives_named(plan: &ImportPlan) -> Vec<NamedArchive> {
    let mut archives: Vec<NamedArchive> = Vec::new();
    let rows = plan
        .inventory
        .references
        .iter()
        .zip(&plan.inventory.resolutions)
        .filter(|(reference, resolution)| {
            reference.form == WrittenForm::CharacterArchive && reached(resolution).is_none()
        });
    for (reference, _) in rows {
        let Some(name) = CharacterArchiveName::parse(&reference.written) else {
            continue;
        };
        let Some(node) = reached(&resolve(&plan.tree, &StoredSpelling, &[name.archive_path()])) else {
            continue;
        };
        let NodeKind::File { source, size } = plan.tree.node(node).kind else {
            continue;
        };
        if archives.iter().any(|archive| archive.source == source) {
            continue;
        }
        let game_path = plan.tree.path(node, &StoredSpelling);
        let input_path = match plan.root.as_str() {
            "." => game_path.clone(),
            root => format!("{root}/{game_path}"),
        };
        archives.push(NamedArchive {
            source,
            size,
            game_path,
            input_path,
        });
    }
    archives
}

/// An archive unpacked, its files numbered from `first_id` on and listed inside `folder`, its
/// own path in the input.
struct UnpackedArchive {
    source: Box<dyn GameSource>,
    first_id: usize,
    folder: String,
}

/// The game with each character archive unpacked into the folder of its own name: the input's
/// other files as they are, then each archive's files.
pub struct UnpackedSource {
    outer: Box<dyn GameSource>,
    /// The archives of the input that are listed unpacked, and so never sent as they are.
    replaced: HashSet<SourceFileId>,
    archives: Vec<UnpackedArchive>,
    listing: SourceListing,
    unpackings: Vec<ArchiveUnpacking>,
}

impl UnpackedSource {
    fn new(
        mut outer: Box<dyn GameSource>,
        named: &[NamedArchive],
        limits: &ArchiveLimits,
    ) -> Result<Self, SourceError> {
        let mut unpackings = Vec::new();
        let mut wanted = HashMap::new();
        let mut held: u64 = 0;
        for archive in named {
            match held
                .checked_add(archive.size)
                .filter(|&total| total <= MOST_HELD_ARCHIVE_BYTES)
            {
                Some(total) => {
                    held = total;
                    wanted.insert(archive.source, archive.size);
                }
                None => unpackings.push(ArchiveUnpacking {
                    path: archive.game_path.clone(),
                    outcome: UnpackingOutcome::LeftPacked(format!(
                        "the character archives together hold more than the {} megabytes held to unpack them",
                        MOST_HELD_ARCHIVE_BYTES / BYTES_PER_MEGABYTE
                    )),
                }),
            }
        }
        let mut memory = MemoryDestination::new(wanted.clone(), MOST_HELD_ARCHIVE_BYTES);
        outer.send_files(&mut memory)?;
        let mut bytes = memory.into_files();
        let mut next_id = next_free_id(outer.listing());
        let mut archives = Vec::new();
        let mut replaced = HashSet::new();
        for archive in named.iter().filter(|archive| wanted.contains_key(&archive.source)) {
            let left_packed = |why: String| ArchiveUnpacking {
                path: archive.game_path.clone(),
                outcome: UnpackingOutcome::LeftPacked(why),
            };
            let Some(archive_bytes) = bytes.remove(&archive.source) else {
                unpackings.push(left_packed("the input didn't give its bytes".to_string()));
                continue;
            };
            let packed_bytes = archive_bytes.len() as u64;
            let source = match SourceFormat::Zip.open_archive(Cursor::new(archive_bytes), packed_bytes, limits) {
                Ok(source) => source,
                Err(error) => {
                    unpackings.push(left_packed(format!("it can't be read: {error}")));
                    continue;
                }
            };
            if let Some(refusal) = limits.refusal(source.listing()) {
                unpackings.push(left_packed(format!("it is refused: {refusal}")));
                continue;
            }
            let files = source
                .listing()
                .entries
                .iter()
                .filter(|entry| entry.kind != ListedKind::Folder)
                .count();
            unpackings.push(ArchiveUnpacking {
                path: archive.game_path.clone(),
                outcome: UnpackingOutcome::Unpacked { files },
            });
            let first_id = next_id;
            next_id += next_free_id(source.listing());
            replaced.insert(archive.source);
            archives.push(UnpackedArchive {
                source,
                first_id,
                folder: archive.input_path.clone(),
            });
        }
        let listing = combined_listing(outer.listing(), &replaced, &archives);
        Ok(Self {
            outer,
            replaced,
            archives,
            listing,
            unpackings,
        })
    }
}

/// The first number after every file `listing` numbers.
fn next_free_id(listing: &SourceListing) -> usize {
    listing.entries.iter().map(|entry| entry.id.0 + 1).max().unwrap_or(0)
}

/// The input's listing with the `replaced` archives left out and each of `archives`' entries
/// listed inside its folder.
///
/// The limits weigh what is unpacked against what is packed: the input's own bytes and the
/// archives' bytes, which it unpacks first. So an archive packed inside a packed game is weighed
/// against its own size, as it is when it is checked alone, not against the game's.
fn combined_listing(
    outer: &SourceListing,
    replaced: &HashSet<SourceFileId>,
    archives: &[UnpackedArchive],
) -> SourceListing {
    let mut listing = SourceListing::default();
    for entry in outer.entries.iter().filter(|entry| !replaced.contains(&entry.id)) {
        listing.add(entry.id, &entry.name.to_string(), entry.kind);
    }
    listing.skipped.extend(outer.skipped.iter().cloned());
    let mut members = outer.members;
    let mut packed_bytes = outer.packed_bytes;
    // What the input's decoders make, the archives included, then what theirs make.
    let mut decoded_bytes = outer.unpacked_bytes();
    for archive in archives {
        let inner = archive.source.listing();
        for entry in &inner.entries {
            let id = SourceFileId(archive.first_id + entry.id.0);
            listing.add(id, &format!("{}/{}", archive.folder, entry.name), entry.kind);
        }
        listing.skipped.extend(inner.skipped.iter().map(|skipped| SkippedEntry {
            name: format!("{}/{}", archive.folder, skipped.name),
            reason: skipped.reason,
        }));
        members = members.saturating_add(inner.members);
        packed_bytes = packed_bytes.map(|bytes| bytes.saturating_add(inner.packed_bytes.unwrap_or_default()));
        decoded_bytes = decoded_bytes.saturating_add(inner.unpacked_bytes());
    }
    listing.members = members;
    listing.packed_bytes = packed_bytes;
    listing.decoded_bytes = decoded_bytes;
    listing
}

impl GameSource for UnpackedSource {
    fn listing(&self) -> &SourceListing {
        &self.listing
    }

    /// Sends what `destination` wants of the input, then of each archive. A source none of whose
    /// files is wanted isn't read: a solid one would be unpacked whole for nothing.
    fn send_files(&mut self, destination: &mut dyn FileDestination) -> Result<(), SourceError> {
        let mut input_files = InputFiles {
            destination: &mut *destination,
            replaced: &self.replaced,
        };
        if wants_any(self.outer.listing(), &input_files) {
            self.outer.send_files(&mut input_files)?;
        }
        for archive in &mut self.archives {
            let mut archive_files = ArchiveFiles {
                destination: &mut *destination,
                first_id: archive.first_id,
            };
            if wants_any(archive.source.listing(), &archive_files) {
                archive.source.send_files(&mut archive_files)?;
            }
        }
        Ok(())
    }
}

/// Whether `destination` wants any file `listing` lists.
fn wants_any(listing: &SourceListing, destination: &dyn FileDestination) -> bool {
    listing
        .entries
        .iter()
        .any(|entry| entry.kind != ListedKind::Folder && destination.wants(entry.id))
}

/// The input's files but the archives listed unpacked, under their own numbers.
struct InputFiles<'a> {
    destination: &'a mut dyn FileDestination,
    replaced: &'a HashSet<SourceFileId>,
}

impl FileDestination for InputFiles<'_> {
    fn wants(&self, id: SourceFileId) -> bool {
        !self.replaced.contains(&id) && self.destination.wants(id)
    }

    fn open(&mut self, id: SourceFileId) -> io::Result<Box<dyn Write>> {
        self.destination.open(id)
    }
}

/// An archive's files, under the numbers the combined listing gives them.
struct ArchiveFiles<'a> {
    destination: &'a mut dyn FileDestination,
    first_id: usize,
}

impl FileDestination for ArchiveFiles<'_> {
    fn wants(&self, id: SourceFileId) -> bool {
        self.destination.wants(SourceFileId(self.first_id + id.0))
    }

    fn open(&mut self, id: SourceFileId) -> io::Result<Box<dyn Write>> {
        self.destination.open(SourceFileId(self.first_id + id.0))
    }
}
