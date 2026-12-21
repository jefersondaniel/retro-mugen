//! [`FolderSource`]: a game in a folder on disk, read without ever changing it.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::archive_limits::ArchiveLimits;
use crate::game_source::{
    FileDestination, GameSource, ListedKind, SkipReason, SourceError, SourceFileId, SourceListing,
};

/// A folder on disk. Links are listed as skipped and never followed.
pub struct FolderSource {
    /// Where each listed file is, by its [`SourceFileId`].
    files: Vec<PathBuf>,
    listing: SourceListing,
    /// The most entries the walk may find before the folder is refused.
    most_entries: u64,
}

impl FolderSource {
    pub fn open(folder: &Path, limits: &ArchiveLimits) -> Result<Self, SourceError> {
        let mut source = Self {
            files: Vec::new(),
            listing: SourceListing::default(),
            most_entries: limits.most_entries,
        };
        source.walk(folder, "")?;
        Ok(source)
    }

    /// Lists what `folder` holds, whose name in the input is `prefix`, in name order.
    fn walk(&mut self, folder: &Path, prefix: &str) -> Result<(), SourceError> {
        let mut entries = fs::read_dir(folder)
            .and_then(|entries| entries.collect::<io::Result<Vec<_>>>())
            .map_err(|error| SourceError(format!("{} can't be listed: {error}", folder.display())))?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            if self.listing.members >= self.most_entries {
                return Err(SourceError(format!(
                    "it holds more than {} entries, the limit (--entry-limit)",
                    self.most_entries
                )));
            }
            let path = entry.path();
            let Some(name) = entry.file_name().to_str().map(|name| format!("{prefix}{name}")) else {
                let written = format!("{prefix}{}", entry.file_name().to_string_lossy());
                self.listing.skip(&written, SkipReason::NameNotUnicode);
                continue;
            };
            // The link itself, never what it points at.
            let file_type = fs::symlink_metadata(&path)
                .map_err(|error| SourceError(format!("{} can't be read: {error}", path.display())))?
                .file_type();
            if file_type.is_symlink() {
                self.listing.skip(&name, SkipReason::Link);
            } else if file_type.is_dir() {
                self.listing
                    .add(SourceFileId(self.files.len()), &name, ListedKind::Folder);
                self.files.push(path.clone());
                self.walk(&path, &format!("{name}/"))?;
            } else if file_type.is_file() {
                let size = entry.metadata().map(|metadata| metadata.len()).unwrap_or_default();
                self.listing
                    .add(SourceFileId(self.files.len()), &name, ListedKind::File { size });
                self.files.push(path);
            } else {
                self.listing.skip(&name, SkipReason::SpecialFile);
            }
        }
        Ok(())
    }
}

impl GameSource for FolderSource {
    fn listing(&self) -> &SourceListing {
        &self.listing
    }

    fn send_files(&mut self, destination: &mut dyn FileDestination) -> Result<(), SourceError> {
        for entry in &self.listing.entries {
            if entry.kind == ListedKind::Folder || !destination.wants(entry.id) {
                continue;
            }
            let path = &self.files[entry.id.0];
            let mut file = fs::File::open(path)
                .map_err(|error| SourceError(format!("{} can't be read: {error}", path.display())))?;
            let mut writer = destination.open(entry.id)?;
            io::copy(&mut file, &mut writer)
                .and_then(|_| writer.flush())
                .map_err(|error| SourceError(format!("{}: {error}", entry.name)))?;
        }
        Ok(())
    }
}
