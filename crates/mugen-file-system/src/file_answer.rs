//! The answers that travel between the host, the cache and loading code.

use crate::{FileBytes, RangeBytes};

/// What the host found when it fetched a [`FileRequest`](crate::FileRequest).
#[derive(Clone, Debug)]
pub enum FileAnswer {
    /// The bytes, held by what the host read them into: a file is not copied on its way
    /// into the cache. For a request with a range, answer [`FoundRange`](Self::FoundRange), even
    /// with the whole file: these bytes would be taken to start where the range does.
    Found(FileBytes),
    /// What a ranged read really fetched: at least the range, up to the whole
    /// file when the host had no way to read only a part.
    FoundRange(RangeBytes),
    /// A ranged read started past the end of the file. Not a failure: the file
    /// is there, and it is shorter than the range supposed.
    PastEnd,
    /// Nothing is at that path (on disk, or an HTTP 404).
    NotFound,
    /// The fetch went wrong, so whether the file exists is unknown: a
    /// network error, an HTTP 500, a disk error… The text says why.
    Failed(String),
}

/// What the cache answers for a path, at once.
#[derive(Clone, Debug)]
pub enum FileLookup {
    Ready(FileBytes),
    /// Requested and not fetched yet: ask again on a later frame.
    Pending,
    /// The host found nothing at that path.
    Missing,
    /// The host could not fetch it; the text says why.
    Failed(String),
}

/// What the cache answers for part of a file, at once.
#[derive(Clone, Debug)]
pub enum RangeLookup {
    /// Bytes that hold the range, or all of it the file has when the file ends
    /// first. They may hold more.
    Ready(RangeBytes),
    /// Requested and not fetched yet: ask again on a later frame.
    Pending,
    /// The range starts past the end of the file.
    PastEnd,
    /// The host found nothing at that path.
    Missing,
    /// The host could not fetch it; the text says why.
    Failed(String),
}

/// What [`FileCache::first_found`](crate::FileCache::first_found) answers.
#[derive(Clone, Debug)]
pub enum FirstFound<'a> {
    /// The first candidate that exists.
    Ready { path: &'a str, bytes: FileBytes },
    /// A candidate is still being fetched: ask again on a later frame.
    Pending,
    /// No candidate exists.
    Missing,
    /// Fetching a candidate failed, so the search stopped there.
    Failed { path: &'a str, reason: String },
}
