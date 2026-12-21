//! [`SourceFormat`]: the kinds of input a game is read from, and how each is opened.

use std::fs::File;
use std::io::{BufReader, Read, Seek};
use std::path::Path;

use crate::archive_limits::ArchiveLimits;
use crate::folder_source::FolderSource;
use crate::game_source::{GameSource, SourceError};
use crate::rar_source::RarSource;
use crate::seven_zip_source::SevenZipSource;
use crate::zip_source::ZipSource;

/// A kind of input, each read by its own [`GameSource`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SourceFormat {
    Folder,
    Zip,
    SevenZip,
    Rar,
}

impl SourceFormat {
    /// The kind of input at `path`: a folder, or an archive by its extension.
    pub fn of(path: &Path) -> Result<Self, SourceError> {
        if path.is_dir() {
            return Ok(Self::Folder);
        }
        if !path.is_file() {
            return Err(SourceError(format!(
                "{} is neither a folder nor a file",
                path.display()
            )));
        }
        let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        Self::of_archive_name(name).ok_or_else(|| {
            SourceError(format!(
                "{} is not a folder or a .zip, .7z or .rar archive",
                path.display()
            ))
        })
    }

    /// The kind of archive a file of name `name` is, by its extension, whatever its case.
    pub fn of_archive_name(name: &str) -> Option<Self> {
        let (_, extension) = name.rsplit_once('.')?;
        match extension.to_ascii_lowercase().as_str() {
            "zip" => Some(Self::Zip),
            "7z" => Some(Self::SevenZip),
            "rar" => Some(Self::Rar),
            _ => None,
        }
    }

    /// Opens the input at `path`, refusing it as soon as it holds more than `limits` allow.
    pub fn open(self, path: &Path, limits: &ArchiveLimits) -> Result<Box<dyn GameSource>, SourceError> {
        if self == Self::Folder {
            return Ok(Box::new(FolderSource::open(path, limits)?));
        }
        let file =
            File::open(path).map_err(|error| SourceError(format!("{} can't be opened: {error}", path.display())))?;
        let packed_bytes = file.metadata()?.len();
        self.open_archive(BufReader::new(file), packed_bytes, limits)
    }

    /// Opens the archive `reader` gives, of `packed_bytes`, refusing it as soon as it holds more
    /// than `limits` allow. A folder can't be read this way.
    pub fn open_archive<R: Read + Seek + Send + 'static>(
        self,
        reader: R,
        packed_bytes: u64,
        limits: &ArchiveLimits,
    ) -> Result<Box<dyn GameSource>, SourceError> {
        Ok(match self {
            Self::Folder => return Err(SourceError("a folder isn't an archive".to_string())),
            Self::Zip => Box::new(ZipSource::new(reader, packed_bytes, limits)?),
            Self::SevenZip => Box::new(SevenZipSource::new(reader, packed_bytes, limits)?),
            Self::Rar => Box::new(RarSource::new(reader, packed_bytes, limits)?),
        })
    }
}
