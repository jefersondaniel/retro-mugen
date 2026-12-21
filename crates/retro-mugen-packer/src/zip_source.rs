//! [`ZipSource`]: a game in a `.zip` archive, read with the pure-Rust `zip` crate.
//!
//! Names without the archive's UTF-8 flag are decoded as the `zip` crate decodes them (code page
//! 437); the report lists every name that isn't ASCII, whose spelling may differ from the one
//! its maker saw.

use std::io::{self, Read, Seek, Write};

use zip::ZipArchive;

use crate::archive_limits::ArchiveLimits;
use crate::game_source::{
    FileDestination, GameSource, ListedKind, SkipReason, SourceError, SourceFileId, SourceListing,
};
use crate::unix_file_type::UnixFileType;
use crate::zip_end_record::stored_entries;

pub struct ZipSource<R: Read + Seek> {
    archive: ZipArchive<R>,
    listing: SourceListing,
}

impl<R: Read + Seek> ZipSource<R> {
    /// Reads the archive's listing. `packed_bytes` is the archive's size.
    pub fn new(mut reader: R, packed_bytes: u64, limits: &ArchiveLimits) -> Result<Self, SourceError> {
        // The count the end record gives, before the reader builds the whole listing.
        let stored =
            stored_entries(&mut reader).map_err(|error| SourceError(format!("not a readable zip archive: {error}")))?;
        if let Some(refusal) = stored.and_then(|stored| limits.members_refusal(stored)) {
            return Err(SourceError(refusal));
        }
        let mut archive =
            ZipArchive::new(reader).map_err(|error| SourceError(format!("not a readable zip archive: {error}")))?;
        // The reader keeps one record of each name, the last one's data in the first one's place,
        // so which copy is meant can't be told: such an archive isn't read. Otherwise its
        // records are its entries, as stored.
        if archive.has_duplicate_names() {
            return Err(SourceError(
                "it holds one name twice, and which copy is meant can't be told".to_string(),
            ));
        }
        if let Some(refusal) = limits.members_refusal(archive.len() as u64) {
            return Err(SourceError(refusal));
        }
        let mut listing = SourceListing::of_archive(packed_bytes);
        for index in 0..archive.len() {
            // The raw entry: its header, without starting to decompress or decrypt it.
            let entry = archive
                .by_index_raw(index)
                .map_err(|error| SourceError(format!("entry {index} can't be read: {error}")))?;
            let Ok(name) = entry.name().map(|name| name.into_owned()) else {
                listing.skip(&String::from_utf8_lossy(entry.name_raw()), SkipReason::NameNotUnicode);
                continue;
            };
            let file_type = entry.unix_mode().map_or(UnixFileType::Unknown, UnixFileType::of);
            if entry.is_symlink() || file_type == UnixFileType::SymbolicLink {
                listing.skip(&name, SkipReason::Link);
            } else if file_type == UnixFileType::Special {
                listing.skip(&name, SkipReason::SpecialFile);
            } else if entry.encrypted() {
                listing.skip(&name, SkipReason::Encrypted);
            } else if entry.is_dir() {
                listing.add(SourceFileId(index), &name, ListedKind::Folder);
            } else {
                listing.add(SourceFileId(index), &name, ListedKind::File { size: entry.size() });
            }
        }
        Ok(Self { archive, listing })
    }
}

impl<R: Read + Seek> GameSource for ZipSource<R> {
    fn listing(&self) -> &SourceListing {
        &self.listing
    }

    fn send_files(&mut self, destination: &mut dyn FileDestination) -> Result<(), SourceError> {
        for entry in &self.listing.entries {
            if entry.kind == ListedKind::Folder || !destination.wants(entry.id) {
                continue;
            }
            let mut file = self
                .archive
                .by_index(entry.id.0)
                .map_err(|error| SourceError(format!("{} can't be unpacked: {error}", entry.name)))?;
            let mut writer = destination.open(entry.id)?;
            io::copy(&mut file, &mut writer)
                .and_then(|_| writer.flush())
                .map_err(|error| SourceError(format!("{}: {error}", entry.name)))?;
        }
        Ok(())
    }
}
