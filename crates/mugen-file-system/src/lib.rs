//! File requests, M.U.G.E.N path rules and a cache of loaded files.
//!
//! This crate never opens files, so the same loading code runs on every
//! host. The conversation goes like this:
//!
//! 1. Loading code asks the [`FileCache`] for a path. The cache answers at
//!    once with a [`FileLookup`]: the bytes, "pending", "missing" or
//!    "failed". Nothing ever waits.
//! 2. A pending path becomes a [`FileRequest`]. Once per frame the host
//!    takes the new requests ([`FileCache::take_requests`]) and fetches them
//!    its own way: a background thread on desktop, `fetch()` on the web.
//! 3. When a fetch ends, the host gives the cache a [`FileAnswer`]: found
//!    (with the bytes), not found, or failed (with the reason).
//! 4. Loading code asks again on a later frame and gets the answer.
//!
//! "Not found" and "failed" are kept apart on purpose. A path that is not
//! found lets a search move on to its next candidate; a failed fetch (a
//! network or disk error) says nothing about whether the file exists, so
//! the search stops there instead of quietly loading another file.
//!
//! Each request says its [`Necessity`]. The host reports any failure of a
//! required file. A search's candidates are optional: the host keeps quiet
//! about a missing one, and the search reports its outcome once, with every
//! place it looked in. What nobody else reports comes out as [`MissingFile`]s.
//!
//! Formats with an index read a file in parts instead, through
//! [`FileCache::read_range`]. Each file keeps its last answer, so later ranges
//! inside it cost no request, and a host that had to fetch the whole file
//! (a web server that ignores `Range`) costs one transfer, not one per range.
//!
//! Where a path written in a file may point is a separate concern, the
//! search paths of [`ContentPath`]. This crate never changes a path's case, so
//! the host's files decide whether `Hero.def` finds `hero.def`: a folder on
//! Linux or a web server says no, one on Windows says yes. Paths use `/`, are
//! relative to the content folder (the one holding `data/`), and never start
//! with `/`.

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

mod file_answer;
mod file_bytes;
mod file_cache;
mod file_request;
mod missing_file;
mod path;

pub use file_answer::{FileAnswer, FileLookup, FirstFound, RangeLookup};
pub use file_bytes::{FileBytes, WeakFileBytes};
pub use file_cache::{FileCache, ReadAhead};
pub use file_request::{ByteRange, FileRequest, Necessity, RangeBytes};
pub use missing_file::MissingFile;
pub use path::{join, normalize, parent_folder, ContentPath};
