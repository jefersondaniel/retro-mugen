//! What loading code asks the host to fetch.

use crate::FileBytes;

/// A range of bytes inside a file.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ByteRange {
    pub start: u64,
    pub length: u64,
}

impl ByteRange {
    pub fn new(start: u64, length: u64) -> Self {
        Self { start, length }
    }

    /// The first byte after the range.
    pub fn end(&self) -> u64 {
        self.start.saturating_add(self.length)
    }
}

/// Bytes of a file and where they start in it.
#[derive(Clone, Debug)]
pub struct RangeBytes {
    pub start: u64,
    pub bytes: FileBytes,
    /// The file's size, when the host knows it.
    pub file_length: Option<u64>,
}

impl RangeBytes {
    /// The first byte after these bytes.
    pub fn end(&self) -> u64 {
        self.start + self.bytes.len() as u64
    }

    /// The part of these bytes inside `range`, shortened when they end first.
    /// `None` when they don't reach its start. A range starting exactly at
    /// their end is empty.
    pub fn part(&self, range: ByteRange) -> Option<&[u8]> {
        if range.start < self.start || range.start > self.end() {
            return None;
        }
        let first = (range.start - self.start) as usize;
        let last = (range.end().min(self.end()) - self.start) as usize;
        Some(&self.bytes[first..last])
    }

    /// Whether these bytes run to the end of the file.
    pub(crate) fn reach_file_end(&self) -> bool {
        self.file_length.is_some_and(|length| self.end() >= length)
    }
}

/// Who says so when a requested file isn't there.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Necessity {
    /// The file is needed: the host reports it missing, as it reports any
    /// failure.
    Required,
    /// The file is one place a search looks in: not finding it sends the
    /// search on, and the search reports its outcome once it ends. The host
    /// reports any other failure.
    Optional,
}

/// A file, or part of one, that loading code is waiting for.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FileRequest {
    pub path: String,
    /// `None` asks for the whole file.
    pub range: Option<ByteRange>,
    pub necessity: Necessity,
    /// Whether whoever asked keeps the bytes after reading them, as sprite and sound files'
    /// readers do. A host may map such a file rather than read it into memory.
    pub kept: bool,
}

impl FileRequest {
    /// A request for the whole file at `path`.
    pub fn whole_file(path: &str, necessity: Necessity) -> Self {
        Self {
            path: path.to_string(),
            range: None,
            necessity,
            kept: false,
        }
    }

    /// A request for the whole file at `path`, whose bytes the asker keeps.
    pub fn whole_file_kept(path: &str, necessity: Necessity) -> Self {
        Self {
            kept: true,
            ..Self::whole_file(path, necessity)
        }
    }
}
