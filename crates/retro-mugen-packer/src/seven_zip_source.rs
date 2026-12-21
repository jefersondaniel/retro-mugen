//! [`SevenZipSource`]: a game in a `.7z` archive, read with the pure-Rust `sevenz-rust2` crate.
//!
//! A 7z archive packs its files in blocks, often one solid block for the whole archive, so a
//! file is reached by unpacking what comes before it in its block. Blocks that hold no wanted
//! file are passed over, and encrypted blocks are never unpacked.

use std::collections::HashSet;
use std::io::{self, Read, Seek, Write};

use sevenz_rust2::{Archive, ArchiveEntry, Block, BlockDecoder, EncoderMethod, Password};

use crate::archive_limits::{ArchiveLimits, MOST_SEVEN_ZIP_DECODER_KIBIBYTES};
use crate::game_source::{
    FileDestination, GameSource, ListedKind, SkipReason, SourceError, SourceFileId, SourceListing,
};
use crate::unix_file_type::UnixFileType;

/// `FILE_ATTRIBUTE_UNIX_EXTENSION`: 7-Zip on Unix sets it when the attributes' high half holds a
/// Unix mode.
const UNIX_EXTENSION_FLAG: u32 = 0x8000;
/// Where the Unix mode starts in the attributes, when [`UNIX_EXTENSION_FLAG`] is set.
const UNIX_MODE_SHIFT: u32 = 16;
/// `FILE_ATTRIBUTE_REPARSE_POINT` of Windows: a link or a junction.
const REPARSE_POINT_FLAG: u32 = 0x400;
/// Threads a block is unpacked with: one, so the import's memory stays what one decoder needs.
const UNPACKING_THREADS: u32 = 1;

pub struct SevenZipSource<R: Read + Seek> {
    archive: Archive,
    source: R,
    listing: SourceListing,
    /// The files listed for copying, by their place in the archive: a file found twice, or left
    /// out, is never sent in the place of the one listed.
    listed_files: HashSet<SourceFileId>,
}

impl<R: Read + Seek> SevenZipSource<R> {
    /// Reads the archive's listing. `packed_bytes` is the archive's size.
    pub fn new(mut source: R, packed_bytes: u64, limits: &ArchiveLimits) -> Result<Self, SourceError> {
        // The limit bounds the header's buffers and the decoder of a packed header.
        let archive =
            Archive::read_with_memory_limit(&mut source, &Password::empty(), MOST_SEVEN_ZIP_DECODER_KIBIBYTES)
                .map_err(|error| SourceError(format!("not a readable 7z archive: {error}")))?;
        if let Some(refusal) = limits.members_refusal(archive.files.len() as u64) {
            return Err(SourceError(refusal));
        }
        let mut listing = SourceListing::of_archive(packed_bytes);
        // A block is unpacked whole to reach any file in it, the entries left out included.
        listing.decoded_bytes = archive
            .blocks
            .iter()
            .filter(|block| !is_encrypted(block))
            .map(Block::get_unpack_size)
            .fold(0, u64::saturating_add);
        let mut listed_files = HashSet::new();
        for (index, entry) in archive.files.iter().enumerate() {
            if entry.is_anti_item {
                continue;
            }
            let id = SourceFileId(index);
            if is_link(entry) {
                listing.skip(&entry.name, SkipReason::Link);
            } else if unix_type(entry) == UnixFileType::Special {
                listing.skip(&entry.name, SkipReason::SpecialFile);
            } else if archive.is_file_encrypted(index) {
                listing.skip(&entry.name, SkipReason::Encrypted);
            } else if entry.is_directory {
                listing.add(id, &entry.name, ListedKind::Folder);
            } else {
                let listed = listing.entries.len();
                listing.add(id, &entry.name, ListedKind::File { size: entry.size });
                if listing.entries.len() > listed {
                    listed_files.insert(id);
                }
            }
        }
        Ok(Self {
            archive,
            source,
            listing,
            listed_files,
        })
    }
}

/// Whether `block` is encrypted, so never unpacked.
fn is_encrypted(block: &Block) -> bool {
    block
        .coders
        .iter()
        .any(|coder| coder.encoder_method_id() == EncoderMethod::ID_AES256_SHA256)
}

fn unix_type(entry: &ArchiveEntry) -> UnixFileType {
    let attributes = entry.windows_attributes();
    if entry.has_windows_attributes && attributes & UNIX_EXTENSION_FLAG != 0 {
        UnixFileType::of(attributes >> UNIX_MODE_SHIFT)
    } else {
        UnixFileType::Unknown
    }
}

fn is_link(entry: &ArchiveEntry) -> bool {
    let reparse_point = entry.has_windows_attributes && entry.windows_attributes() & REPARSE_POINT_FLAG != 0;
    reparse_point || unix_type(entry) == UnixFileType::SymbolicLink
}

impl<R: Read + Seek> GameSource for SevenZipSource<R> {
    fn listing(&self) -> &SourceListing {
        &self.listing
    }

    fn send_files(&mut self, destination: &mut dyn FileDestination) -> Result<(), SourceError> {
        let password = Password::empty();
        let mut sent = HashSet::new();
        for (block_index, block) in self.archive.blocks.iter().enumerate() {
            if is_encrypted(block) {
                continue;
            }
            let decoder = BlockDecoder::new_with_memory_limit(
                UNPACKING_THREADS,
                MOST_SEVEN_ZIP_DECODER_KIBIBYTES,
                block_index,
                &self.archive,
                &password,
                &mut self.source,
            );
            // The block's entries by their place in the archive, in the order the decoder hands
            // them over: every entry of the block's span, those holding no bytes too, such as a
            // folder or an empty file listed between two files.
            let first = self.archive.stream_map.block_first_file_index[block_index];
            let in_block: Vec<SourceFileId> = (first..first + decoder.entries().len()).map(SourceFileId).collect();
            let listed_files = &self.listed_files;
            let wanted = |id: &SourceFileId| listed_files.contains(id) && destination.wants(*id);
            if !in_block.iter().any(wanted) {
                continue;
            }
            let mut handed = in_block.iter();
            let mut failure = None;
            let result = decoder.for_each_entries(&mut |entry, data| {
                let Some(&id) = handed.next() else {
                    failure = Some(SourceError(format!(
                        "{}: the block holds more files than it lists",
                        entry.name
                    )));
                    return Ok(false);
                };
                if !listed_files.contains(&id) || !destination.wants(id) || !sent.insert(id) {
                    return Ok(true);
                }
                let copied = destination
                    .open(id)
                    .and_then(|mut writer| io::copy(data, &mut writer).and_then(|_| writer.flush()));
                match copied {
                    Ok(()) => Ok(true),
                    Err(error) => {
                        failure = Some(SourceError(format!("{}: {error}", entry.name)));
                        Ok(false)
                    }
                }
            });
            if let Some(failure) = failure {
                return Err(failure);
            }
            result.map_err(|error| SourceError(format!("a block of the archive can't be unpacked: {error}")))?;
        }
        // Files of no bytes belong to no block.
        for entry in &self.listing.entries {
            let empty = entry.kind == (ListedKind::File { size: 0 });
            if empty && !sent.contains(&entry.id) && destination.wants(entry.id) {
                destination.open(entry.id)?.flush()?;
            }
        }
        Ok(())
    }
}
