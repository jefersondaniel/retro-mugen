//! [`RarSource`]: a game in a `.rar` archive, read with the pure-Rust `rars` crate, every RAR
//! version from 1.3 to 7. An archive split into volumes isn't read.

use std::collections::HashSet;
use std::io::{self, Read, Seek};

use rars::{Archive, ArchiveMember, ArchiveReadOptions, ArchiveReader, AttrSource, ExtractionDecision};

use crate::archive_limits::{
    ArchiveLimits, MOST_RAR_DICTIONARY_BYTES, MOST_RAR_HEADER_BYTES, MOST_RAR_WORKSPACE_BYTES,
};
use crate::game_source::{
    FileDestination, GameSource, ListedKind, SkipReason, SourceError, SourceFileId, SourceListing,
};
use crate::unix_file_type::UnixFileType;

/// `FILE_ATTRIBUTE_REPARSE_POINT` of Windows: a link or a junction.
const REPARSE_POINT_FLAG: u64 = 0x400;

pub struct RarSource {
    archive: Archive,
    listing: SourceListing,
    /// The files listed for copying, by their place among the archive's members: a member
    /// found twice, or left out, is never sent in the place of the one listed.
    listed_files: HashSet<SourceFileId>,
    /// Whether a member is packed with those before it, so none can be passed over unread.
    solid: bool,
    /// The most the archive may unpack to, which extraction is held to.
    most_bytes: u64,
}

impl RarSource {
    /// Reads the archive's listing. `packed_bytes` is the archive's size.
    pub fn new<R: Read + Seek + Send + 'static>(
        reader: R,
        packed_bytes: u64,
        limits: &ArchiveLimits,
    ) -> Result<Self, SourceError> {
        let parsing = ArchiveReadOptions::new()
            .with_max_header_count(limits.most_rar_headers())
            .with_max_header_bytes(MOST_RAR_HEADER_BYTES);
        let archive = ArchiveReader::read_reader_with_options(reader, parsing)
            .map_err(|error| SourceError(format!("not a readable RAR archive: {error}")))?;
        if archive.is_volume() {
            return Err(SourceError(
                "a RAR archive split into volumes isn't read: join it into one archive first".to_string(),
            ));
        }
        if let Some(refusal) = limits.members_refusal(archive.members().count() as u64) {
            return Err(SourceError(refusal));
        }
        let mut listing = SourceListing::of_archive(packed_bytes);
        let mut listed_files = HashSet::new();
        let mut solid = false;
        // What a solid archive's decoder makes: every member holding bytes, wanted or not.
        let mut plain_member_bytes: u64 = 0;
        for (index, member) in archive.members().enumerate() {
            let Some(name) = member_name(&member) else {
                listing.skip(&member.meta.name_lossy(), SkipReason::NameNotUnicode);
                continue;
            };
            let meta = &member.meta;
            let id = SourceFileId(index);
            solid |= member.is_solid();
            if !meta.is_directory && !meta.is_redirection && !meta.is_encrypted {
                plain_member_bytes = plain_member_bytes.saturating_add(meta.unpacked_size);
            }
            let unix_type = match meta.attr_source() {
                AttrSource::Unix => UnixFileType::of(meta.file_attr as u32),
                _ => UnixFileType::Unknown,
            };
            let reparse_point = meta.attr_source() == AttrSource::Dos && meta.file_attr & REPARSE_POINT_FLAG != 0;
            if meta.is_redirection || reparse_point || unix_type == UnixFileType::SymbolicLink {
                listing.skip(&name, SkipReason::Link);
            } else if unix_type == UnixFileType::Special {
                listing.skip(&name, SkipReason::SpecialFile);
            } else if meta.is_encrypted {
                listing.skip(&name, SkipReason::Encrypted);
            } else if meta.is_directory {
                listing.add(id, &name, ListedKind::Folder);
            } else {
                let listed = listing.entries.len();
                listing.add(
                    id,
                    &name,
                    ListedKind::File {
                        size: meta.unpacked_size,
                    },
                );
                if listing.entries.len() > listed {
                    listed_files.insert(id);
                }
            }
        }
        if solid {
            listing.decoded_bytes = plain_member_bytes;
        }
        Ok(Self {
            archive,
            listing,
            listed_files,
            solid,
            most_bytes: limits.most_bytes,
        })
    }
}

/// The member's name as text, from the Unicode name the archive keeps when it has one.
fn member_name(member: &ArchiveMember) -> Option<String> {
    let decoded = member.decoded_name(None).ok()?;
    String::from_utf8(decoded.into_owned()).ok()
}

impl GameSource for RarSource {
    fn listing(&self) -> &SourceListing {
        &self.listing
    }

    fn send_files(&mut self, destination: &mut dyn FileDestination) -> Result<(), SourceError> {
        let mut failure = None;
        // Extraction asks about every member once, in the order the listing numbered them.
        let mut ordinal = 0;
        let mut sent = HashSet::new();
        let result = self
            .archive
            .extract_with_control(extraction_options(self.most_bytes), |member| {
                let id = SourceFileId(ordinal);
                ordinal += 1;
                let wanted = self.listed_files.contains(&id) && destination.wants(id) && sent.insert(id);
                let plain_file = !member.meta.is_directory && !member.meta.is_redirection;
                match wanted {
                    // A solid archive's member is unpacked even when unwanted, for those after it.
                    false if self.solid && plain_file && !member.meta.is_encrypted => {
                        Ok(ExtractionDecision::Extract(Box::new(io::sink())))
                    }
                    false => Ok(ExtractionDecision::Skip),
                    true => match destination.open(id) {
                        Ok(writer) => Ok(ExtractionDecision::Extract(writer)),
                        Err(error) => {
                            failure = Some(SourceError(format!("{}: {error}", member.meta.name_lossy())));
                            Ok(ExtractionDecision::Stop)
                        }
                    },
                }
            });
        if let Some(failure) = failure {
            return Err(failure);
        }
        result
            .map(|_| ())
            .map_err(|error| SourceError(format!("the archive can't be unpacked: {error}")))
    }
}

/// How members are unpacked: within the limits on dictionaries, decoder memory and output, so an
/// archive can't make the decoder take more memory than a real game needs.
fn extraction_options<'a>(most_bytes: u64) -> ArchiveReadOptions<'a> {
    ArchiveReadOptions::new()
        .with_rar50_dictionary_size_limit(MOST_RAR_DICTIONARY_BYTES)
        .with_max_reader_workspace_bytes(MOST_RAR_WORKSPACE_BYTES)
        .with_max_total_output_bytes(most_bytes)
}
