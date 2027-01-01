//! The cache between loading code and the host: what was asked for, what
//! arrived, and what is still on its way.

use std::collections::HashMap;

use crate::{
    ByteRange, FileAnswer, FileBytes, FileLookup, FileRequest, FirstFound, MissingFile, Necessity, RangeBytes,
    RangeLookup, WeakFileBytes,
};

/// How much a read that keeps going through a file fetches at first.
const FIRST_READ_AHEAD: u64 = 4 * 1024;
/// The most a read that keeps going through a file fetches at once. Files with a
/// chain of headers hold about one image between two headers, so read-ahead
/// mostly fetches images; this keeps one request from fetching too many.
const LARGEST_READ_AHEAD: u64 = 1024 * 1024;

/// How much more than the asked range to fetch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReadAhead {
    /// Just the range: its end is known, and nothing after it is wanted.
    None,
    /// More each time, for going through a file without knowing how far: few
    /// requests when the end is far, few bytes when it is near.
    Growing,
}

/// A read of a part of a file, on its way.
#[derive(Clone, Copy, Debug)]
struct RangeInFlight {
    range: ByteRange,
    read_ahead: ReadAhead,
    /// Whether the file was abandoned since, and not asked for again: nobody waits for the bytes.
    abandoned: bool,
}

/// What the cache knows about a file that is being read in parts.
#[derive(Debug)]
struct RangedFile {
    read_ahead: u64,
    /// The last answer to a read going through the file. Kept apart from exact
    /// reads: a sprite's palette can be far behind where a walk has got to, and
    /// a walk that lost its bytes to it would fetch them again for every sprite.
    held_ahead: Option<RangeBytes>,
    /// The last answer to a read of just what was asked.
    held_exact: Option<RangeBytes>,
    in_flight: Option<RangeInFlight>,
    /// Where the file is known to end, from a range that started past it.
    outcome: Option<RangeOutcome>,
    /// The most any read of the file needed it.
    necessity: Necessity,
}

#[derive(Clone, Debug)]
enum RangeOutcome {
    /// Not there. `reported` once something has said so.
    Missing {
        reported: bool,
    },
    Failed(String),
    /// A range starting here or later is past the end.
    PastEndFrom(u64),
}

impl Default for RangedFile {
    fn default() -> Self {
        Self {
            read_ahead: FIRST_READ_AHEAD,
            held_ahead: None,
            held_exact: None,
            in_flight: None,
            outcome: None,
            necessity: Necessity::Optional,
        }
    }
}

impl RangedFile {
    /// The bytes held that answer `range`, or say it starts past the end.
    fn held_answer(&self, range: ByteRange) -> Option<&RangeBytes> {
        [&self.held_ahead, &self.held_exact].into_iter().flatten().find(|held| {
            let holds_it = range.start >= held.start && range.end() <= held.end();
            let ends_first = held.reach_file_end() && range.start >= held.start;
            holds_it || ends_first
        })
    }

    /// Keeps the answer to `read` where that read belongs, unless it was abandoned.
    fn hold(&mut self, read: RangeInFlight, bytes: RangeBytes) {
        if read.abandoned {
            return;
        }
        match read.read_ahead {
            ReadAhead::None => self.held_exact = Some(bytes),
            ReadAhead::Growing => self.held_ahead = Some(bytes),
        }
    }
}

/// What the cache knows about one request.
#[derive(Clone, Debug)]
enum Entry {
    /// Asked for, as much as the askers so far need it; the host has not
    /// answered yet.
    Requested(Necessity),
    Ready(FileBytes),
    /// Let go of by [`FileCache::release`], and found again while anything else still holds
    /// the bytes: a file read by two owners isn't fetched and held twice.
    Released(WeakFileBytes),
    /// Not there. `reported` once something has said so: the host, for a
    /// required request, or the search that missed it.
    Missing {
        reported: bool,
    },
    Failed(String),
}

impl Entry {
    fn lookup(&self) -> FileLookup {
        match self {
            Entry::Requested(_) | Entry::Released(_) => FileLookup::Pending,
            Entry::Ready(bytes) => FileLookup::Ready(bytes.clone()),
            Entry::Missing { .. } => FileLookup::Missing,
            Entry::Failed(reason) => FileLookup::Failed(reason.clone()),
        }
    }

    /// The entry for what the host answered, when the askers need the file
    /// as much as `needed`.
    fn from_answer(answer: FileAnswer, needed: Necessity) -> Self {
        match answer {
            FileAnswer::Found(bytes) => Entry::Ready(bytes),
            FileAnswer::FoundRange(part) => Entry::Ready(part.bytes),
            FileAnswer::PastEnd | FileAnswer::NotFound => Entry::Missing {
                reported: needed == Necessity::Required,
            },
            FileAnswer::Failed(reason) => Entry::Failed(reason),
        }
    }
}

/// What to report for a file a required request found missing, once: nothing
/// when the host already did, as it does for a request that was required when
/// sent.
fn unreported_requirement(path: &str, needed: Necessity, sent: Necessity) -> Option<MissingFile> {
    (needed == Necessity::Required && sent == Necessity::Optional)
        .then(|| MissingFile::Required { path: path.to_string() })
}

/// Loaded files, and the requests for files that are not loaded yet.
///
/// A file's bytes stay here until [`FileCache::release`] drops them. Data
/// that reads its bytes lazily (sprite and sound files decode an entry the
/// first time it is used) shares the same [`FileBytes`], so keeping it here costs
/// no second copy. "Not found" answers are remembered too, so a missing
/// path is asked for only once.
///
/// Each request is [`Necessity::Required`] or [`Necessity::Optional`]. The
/// host reports every failure of a required one, a missing file included;
/// an optional one is a place a search looks in, whose miss the search
/// reports once it ends ([`FileCache::report_left_out`]), or turns into an
/// error of its own. A required request that meets an unreported miss, cached
/// or still on its way, adds a [`MissingFile`] for the game to report
/// ([`FileCache::take_missing_files`]).
#[derive(Default, Debug)]
pub struct FileCache {
    /// Whole files, by path. Kept apart from ranges so that asking for a
    /// path, which loading code does every frame while it waits, needs no
    /// allocation.
    files: HashMap<String, Entry>,
    /// Files being read in parts, by path.
    ranged: HashMap<String, RangedFile>,
    /// Requests made since the host last took them.
    waiting: Vec<FileRequest>,
    /// How many requests the host has not answered yet.
    unanswered: usize,
    /// Whether a host answered a range with more than it was asked for: reads
    /// of parts then cost whole files.
    host_ignores_ranges: bool,
    /// Every request made, in order, when asked to keep them.
    history: Option<Vec<FileRequest>>,
    /// Missing files not reported to the player yet.
    missing_files: Vec<MissingFile>,
}

impl FileCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// A cache that remembers every request, for checking what was loaded.
    /// A running game doesn't keep this, as it would only ever grow.
    pub fn recording() -> Self {
        Self {
            history: Some(Vec::new()),
            ..Self::default()
        }
    }

    /// How many bytes of files it holds in memory, whole files and parts: what loading keeps,
    /// which shouldn't grow as the same screens come round again. Mapped files aren't in it.
    pub fn held_bytes(&self) -> usize {
        let whole: usize = self
            .files
            .values()
            .map(|entry| match entry {
                Entry::Ready(bytes) if !bytes.is_mapped() => bytes.len(),
                _ => 0,
            })
            .sum();
        let parts: usize = self
            .ranged
            .values()
            .flat_map(|file| [&file.held_ahead, &file.held_exact])
            .flatten()
            .map(|part| part.bytes.len())
            .sum();
        whole + parts
    }

    /// How many bytes of the whole files it holds are mappings of them, which the system reads
    /// in and drops as it needs.
    pub fn mapped_bytes(&self) -> usize {
        self.files
            .values()
            .map(|entry| match entry {
                Entry::Ready(bytes) if bytes.is_mapped() => bytes.len(),
                _ => 0,
            })
            .sum()
    }

    /// The whole file at `path`, requesting it if needed. The file is
    /// required: the host reports it missing.
    pub fn file(&mut self, path: &str) -> FileLookup {
        self.whole_file(path, Necessity::Required, false)
    }

    /// The whole file at `path`, as one place a search looks in: a missing
    /// file is the caller's to report.
    pub fn optional_file(&mut self, path: &str) -> FileLookup {
        self.whole_file(path, Necessity::Optional, false)
    }

    /// The whole file at `path`, requesting it if needed; `kept` when the asker keeps its bytes.
    fn whole_file(&mut self, path: &str, necessity: Necessity, kept: bool) -> FileLookup {
        let request = |path: &str| match kept {
            true => FileRequest::whole_file_kept(path, necessity),
            false => FileRequest::whole_file(path, necessity),
        };
        if let Some(entry) = self.files.get_mut(path) {
            if let Entry::Released(released) = entry {
                match released.upgrade() {
                    Some(bytes) => *entry = Entry::Ready(bytes),
                    None => {
                        *entry = Entry::Requested(necessity);
                        self.request(request(path));
                        return FileLookup::Pending;
                    }
                }
            }
            if necessity == Necessity::Required {
                match entry {
                    Entry::Requested(needed) => *needed = Necessity::Required,
                    Entry::Missing { reported } if !*reported => {
                        *reported = true;
                        self.missing_files
                            .push(MissingFile::Required { path: path.to_string() });
                    }
                    _ => {}
                }
            }
            return entry.lookup();
        }
        self.files.insert(path.to_string(), Entry::Requested(necessity));
        self.request(request(path));
        FileLookup::Pending
    }

    /// Part of the file at `path`, requesting it if needed. Answers from the
    /// bytes of the last read of this file when they hold the range. Asking
    /// again while waiting allocates nothing. The file is required: the host
    /// reports it missing.
    pub fn read_range(&mut self, path: &str, range: ByteRange, read_ahead: ReadAhead) -> RangeLookup {
        self.range_of(path, range, read_ahead, Necessity::Required)
    }

    /// [`Self::read_range`] of a file that is one place a search looks in: a
    /// missing file is the caller's to report.
    pub fn optional_read_range(&mut self, path: &str, range: ByteRange, read_ahead: ReadAhead) -> RangeLookup {
        self.range_of(path, range, read_ahead, Necessity::Optional)
    }

    fn range_of(&mut self, path: &str, range: ByteRange, read_ahead: ReadAhead, necessity: Necessity) -> RangeLookup {
        if !self.ranged.contains_key(path) {
            self.ranged.insert(path.to_string(), RangedFile::default());
        }
        let file = self.ranged.get_mut(path).expect("just inserted");
        if necessity == Necessity::Required {
            file.necessity = Necessity::Required;
            if let Some(RangeOutcome::Missing { reported }) = &mut file.outcome {
                if !*reported {
                    *reported = true;
                    self.missing_files
                        .push(MissingFile::Required { path: path.to_string() });
                }
            }
        }
        match &file.outcome {
            Some(RangeOutcome::Missing { .. }) => return RangeLookup::Missing,
            Some(RangeOutcome::Failed(reason)) => return RangeLookup::Failed(reason.clone()),
            Some(RangeOutcome::PastEndFrom(end)) if range.start >= *end => return RangeLookup::PastEnd,
            _ => {}
        }
        if let Some(held) = file.held_answer(range) {
            if range.start > held.end() {
                return RangeLookup::PastEnd;
            }
            return RangeLookup::Ready(held.clone());
        }
        if let Some(read) = &mut file.in_flight {
            read.abandoned = false;
            return RangeLookup::Pending;
        }
        let fetched = match read_ahead {
            ReadAhead::None => range,
            ReadAhead::Growing => {
                let length = range.length.max(file.read_ahead);
                file.read_ahead = (file.read_ahead * 2).min(LARGEST_READ_AHEAD);
                ByteRange::new(range.start, length)
            }
        };
        file.in_flight = Some(RangeInFlight {
            range: fetched,
            read_ahead,
            abandoned: false,
        });
        let necessity = file.necessity;
        self.request(FileRequest {
            path: path.to_string(),
            range: Some(fetched),
            necessity,
            kept: false,
        });
        RangeLookup::Pending
    }

    /// Whether [`Self::read_range`] would ask the host for this range: nothing
    /// known about the file answers it, and no read of that file is on its way.
    pub fn would_request(&self, path: &str, range: ByteRange) -> bool {
        let Some(file) = self.ranged.get(path) else {
            return true;
        };
        let known_outcome = match &file.outcome {
            Some(RangeOutcome::PastEndFrom(end)) => range.start >= *end,
            Some(RangeOutcome::Missing { .. } | RangeOutcome::Failed(_)) => true,
            None => false,
        };
        if known_outcome || file.in_flight.is_some() {
            return false;
        }
        file.held_answer(range).is_none()
    }

    /// How many reads of parts of files have not been answered yet.
    pub fn range_reads_in_flight(&self) -> usize {
        self.ranged.values().filter(|file| file.in_flight.is_some()).count()
    }

    /// Whether a host answered a range with more than it was asked for. Each
    /// read of a part of a file may then cost the whole file.
    pub fn host_ignores_ranges(&self) -> bool {
        self.host_ignores_ranges
    }

    /// Drops the bytes held for the file at `path`. What is known about it
    /// stays, so a later read goes on from there.
    pub fn release_range(&mut self, path: &str) {
        if let Some(file) = self.ranged.get_mut(path) {
            file.held_ahead = None;
            file.held_exact = None;
        }
    }

    /// [`Self::release_range`] for a reader that goes before it has what it asked for: the bytes on
    /// their way are dropped too as they arrive, unless the file is asked for again before.
    pub fn abandon_range(&mut self, path: &str) {
        self.release_range(path);
        if let Some(read) = self.ranged.get_mut(path).and_then(|file| file.in_flight.as_mut()) {
            read.abandoned = true;
        }
    }

    /// Forgets every file being read in parts. Answers still on their way are
    /// thrown away when they arrive. A file known to be missing stays known, as
    /// a whole one does: it holds no bytes, and the next session's search
    /// neither asks for it again nor reports it again.
    pub fn forget_ranges(&mut self) {
        self.unanswered -= self.range_reads_in_flight();
        self.ranged.retain(|_, file| {
            let missing = matches!(file.outcome, Some(RangeOutcome::Missing { .. }));
            file.held_ahead = None;
            file.held_exact = None;
            missing
        });
    }

    /// Forgets the whole files whose fetch failed, so asking again fetches
    /// them again. A failure can be temporary, and a new session asks for its
    /// files again.
    pub fn forget_failures(&mut self) {
        self.files.retain(|_, entry| !matches!(entry, Entry::Failed(_)));
    }

    /// The first of `candidates` that exists: how a path written in a
    /// M.U.G.E.N file is found among its search paths (see
    /// [`ContentPath`](crate::ContentPath)).
    ///
    /// Candidates are tried one at a time, in order:
    /// - a candidate that is ready wins;
    /// - a candidate still being fetched stops the search for this frame.
    ///   Later candidates are not requested yet, so a lower-priority file is
    ///   never downloaded when a higher one exists;
    /// - a candidate the host did not find moves the search to the next one;
    /// - a candidate whose fetch failed ends the search with that failure.
    ///   The file may exist, so falling back to the next candidate could
    ///   quietly load a different file (another motif, for instance).
    ///
    /// Each miss therefore costs one round trip to the host: about a frame
    /// on desktop, a network request on the web. Call it again each frame
    /// with the same candidates until it stops answering
    /// [`FirstFound::Pending`]; asking about a known path allocates nothing.
    ///
    /// Candidates are [`Necessity::Optional`]: the host reports no missing
    /// one. When it answers [`FirstFound::Missing`], the caller reports the
    /// search once, with every candidate ([`Self::report_left_out`], or an
    /// error of its own). A failure other than a missing file is still the
    /// host's to report.
    pub fn first_found<'a>(&mut self, candidates: &'a [String]) -> FirstFound<'a> {
        self.first_found_as(candidates, false)
    }

    /// [`Self::first_found`], for a file whose bytes the caller keeps after reading them, as a
    /// sprite or sound file's reader does: the host may map it rather than read it into memory.
    pub fn first_found_kept<'a>(&mut self, candidates: &'a [String]) -> FirstFound<'a> {
        self.first_found_as(candidates, true)
    }

    fn first_found_as<'a>(&mut self, candidates: &'a [String], kept: bool) -> FirstFound<'a> {
        for candidate in candidates {
            match self.whole_file(candidate, Necessity::Optional, kept) {
                FileLookup::Ready(bytes) => return FirstFound::Ready { path: candidate, bytes },
                FileLookup::Pending => return FirstFound::Pending,
                FileLookup::Missing => continue,
                FileLookup::Failed(reason) => {
                    return FirstFound::Failed {
                        path: candidate,
                        reason,
                    }
                }
            }
        }
        FirstFound::Missing
    }

    /// A search found its file at none of `candidates` and goes on without
    /// it: reports it once, as `what()` names it. Nothing is reported when
    /// each of them was already, so a search made again, by a new session
    /// or the next fight, doesn't say it again; nor for a candidate that
    /// isn't known to be missing. Allocates only when it reports.
    pub fn report_left_out(&mut self, candidates: &[String], what: impl FnOnce() -> String) {
        self.report_once(candidates, || MissingFile::LeftOut {
            what: what(),
            looked_for: candidates.to_vec(),
        });
    }

    /// A search found its file, but at none of the places it was found does
    /// the file `missing()` names it needs exist, so it goes on without the
    /// file: reports it once, with every path `looked_for`, the files it
    /// found and the ones they need, in the order it read them. The same
    /// rules as [`Self::report_left_out`].
    pub fn report_left_out_without(
        &mut self,
        looked_for: &[String],
        what: impl FnOnce() -> String,
        missing: impl FnOnce() -> String,
    ) {
        self.report_once(looked_for, || MissingFile::NeedsMissing {
            what: what(),
            missing: missing(),
            looked_for: looked_for.to_vec(),
        });
    }

    /// Adds `report()` when one of `paths` is a miss nobody reported, and marks
    /// each of them reported.
    fn report_once(&mut self, paths: &[String], report: impl FnOnce() -> MissingFile) {
        let unreported = paths.iter().any(|path| {
            let whole = matches!(self.files.get(path.as_str()), Some(Entry::Missing { reported: false }));
            let part = matches!(
                self.ranged.get(path.as_str()).and_then(|file| file.outcome.as_ref()),
                Some(RangeOutcome::Missing { reported: false })
            );
            whole || part
        });
        if !unreported {
            return;
        }
        for path in paths {
            if let Some(Entry::Missing { reported }) = self.files.get_mut(path.as_str()) {
                *reported = true;
            }
            if let Some(RangeOutcome::Missing { reported }) = self
                .ranged
                .get_mut(path.as_str())
                .and_then(|file| file.outcome.as_mut())
            {
                *reported = true;
            }
        }
        self.missing_files.push(report());
    }

    /// The missing files to report since the last call. Allocates nothing
    /// when there are none.
    pub fn take_missing_files(&mut self) -> Vec<MissingFile> {
        std::mem::take(&mut self.missing_files)
    }

    fn request(&mut self, request: FileRequest) {
        self.unanswered += 1;
        if let Some(history) = &mut self.history {
            history.push(request.clone());
        }
        self.waiting.push(request);
    }

    /// The requests made since the last call, for the host to fetch.
    pub fn take_requests(&mut self) -> Vec<FileRequest> {
        std::mem::take(&mut self.waiting)
    }

    /// Stores what the host answered for `request`.
    pub fn complete(&mut self, request: FileRequest, answer: FileAnswer) {
        match request.range {
            None => {
                let needed = match self.files.get(&request.path) {
                    Some(Entry::Requested(needed)) => Some(*needed),
                    _ => None,
                };
                let entry = Entry::from_answer(answer, needed.unwrap_or(request.necessity));
                if matches!(entry, Entry::Missing { .. }) {
                    let needed = needed.unwrap_or(request.necessity);
                    self.missing_files
                        .extend(unreported_requirement(&request.path, needed, request.necessity));
                }
                self.files.insert(request.path, entry);
                if needed.is_some() {
                    self.unanswered -= 1;
                }
            }
            Some(range) => self.complete_range(&request.path, range, request.necessity, answer),
        }
    }

    fn complete_range(&mut self, path: &str, range: ByteRange, request_necessity: Necessity, answer: FileAnswer) {
        // A file forgotten while its read travelled wants no answer.
        let Some(file) = self.ranged.get_mut(path) else {
            return;
        };
        let Some(read) = file.in_flight.filter(|read| read.range == range) else {
            return;
        };
        file.in_flight = None;
        self.unanswered -= 1;
        match answer {
            FileAnswer::FoundRange(bytes) => {
                if bytes.bytes.len() as u64 > range.length {
                    self.host_ignores_ranges = true;
                }
                file.hold(read, bytes);
            }
            FileAnswer::Found(bytes) => file.hold(
                read,
                RangeBytes {
                    start: range.start,
                    bytes,
                    file_length: None,
                },
            ),
            FileAnswer::PastEnd => file.outcome = Some(RangeOutcome::PastEndFrom(range.start)),
            FileAnswer::NotFound => {
                // What earlier reads fetched is of a file that isn't there now: let it go, and
                // keep only that it is missing.
                file.held_ahead = None;
                file.held_exact = None;
                file.outcome = Some(RangeOutcome::Missing {
                    reported: file.necessity == Necessity::Required,
                });
                self.missing_files
                    .extend(unreported_requirement(path, file.necessity, request_necessity));
            }
            FileAnswer::Failed(reason) => file.outcome = Some(RangeOutcome::Failed(reason)),
        }
    }

    /// Whether any request is still waiting for the host.
    pub fn is_waiting(&self) -> bool {
        self.unanswered > 0
    }

    /// Every request made so far, in order, on a [`recording`] cache. Releasing
    /// a file does not remove it from the history.
    ///
    /// [`recording`]: FileCache::recording
    pub fn history(&self) -> &[FileRequest] {
        self.history.as_deref().unwrap_or_default()
    }

    /// Drops the cache's hold on the file at `path`, once the data read from it
    /// no longer needs the bytes. The memory is freed when nothing else holds
    /// them. Asking for the path again finds them while something else still
    /// does, and fetches the file again once nothing does.
    ///
    /// Only a file something else still holds is remembered, and forgotten once nothing does:
    /// the files told of stay those in use, however many a session reads.
    pub fn release(&mut self, path: &str) {
        if let Some(entry) = self.files.get_mut(path) {
            if let Entry::Ready(bytes) = entry {
                *entry = Entry::Released(bytes.downgrade());
            }
        }
        // What nothing else held went with the cache's hold, and is forgotten here with any
        // other file let go of since. Loading lets go of files a few at a time, as it reads
        // them, so looking through the few hundred remembered at most costs microseconds.
        self.files
            .retain(|_, entry| !matches!(entry, Entry::Released(released) if released.is_gone()));
    }
}

#[cfg(test)]
mod missing_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn found(bytes: &[u8]) -> FileAnswer {
        FileAnswer::Found(bytes.into())
    }

    #[test]
    fn a_missing_file_is_requested_once_until_completed() {
        let mut cache = FileCache::new();
        assert!(matches!(cache.file("data/system.def"), FileLookup::Pending));
        assert!(matches!(cache.file("data/system.def"), FileLookup::Pending));
        let requests = cache.take_requests();
        assert_eq!(requests.len(), 1);
        assert!(cache.is_waiting());
        cache.complete(requests[0].clone(), found(b"abc"));
        assert!(matches!(cache.file("data/system.def"), FileLookup::Ready(bytes) if &*bytes == b"abc"));
        assert!(!cache.is_waiting());
    }

    #[test]
    fn first_found_tries_candidates_in_order() {
        let mut cache = FileCache::new();
        let candidates = ["data/mugen1/a.snd".to_string(), "data/a.snd".to_string()];
        assert!(matches!(cache.first_found(&candidates), FirstFound::Pending));
        let first = cache.take_requests().remove(0);
        assert_eq!(first.path, "data/mugen1/a.snd");
        cache.complete(first, FileAnswer::NotFound);
        assert!(matches!(cache.first_found(&candidates), FirstFound::Pending));
        let second = cache.take_requests().remove(0);
        cache.complete(second, found(&[1]));
        assert!(matches!(cache.first_found(&candidates), FirstFound::Ready { path, .. } if path == "data/a.snd"));
    }

    #[test]
    fn a_failed_fetch_stops_the_search_instead_of_falling_back() {
        let mut cache = FileCache::new();
        let candidates = ["data/mugen1/system.def".to_string(), "data/system.def".to_string()];
        cache.first_found(&candidates);
        let first = cache.take_requests().remove(0);
        cache.complete(first, FileAnswer::Failed("HTTP 500".to_string()));
        assert!(matches!(
            cache.first_found(&candidates),
            FirstFound::Failed { path: "data/mugen1/system.def", reason } if reason == "HTTP 500"
        ));
        assert!(cache.take_requests().is_empty(), "the fallback is never requested");
    }

    #[test]
    fn released_files_leave_memory_but_stay_in_the_history() {
        let mut cache = FileCache::recording();
        cache.file("data/system.def");
        let request = cache.take_requests().remove(0);
        cache.complete(request, found(b"abc"));
        let FileLookup::Ready(bytes) = cache.file("data/system.def") else {
            panic!("ready")
        };
        cache.release("data/system.def");
        let weak = bytes.downgrade();
        drop(bytes);
        assert!(weak.upgrade().is_none(), "the cache holds no copy");
        assert_eq!(cache.history().len(), 1);
        assert!(matches!(cache.file("data/system.def"), FileLookup::Pending));
        assert_eq!(cache.history().len(), 2, "asking again fetches again");
    }

    /// A storyboard that names the motif's sprite file lets go of it when it ends, while the
    /// motif still holds the bytes: the next storyboard that names it must find those bytes,
    /// not fetch and hold the file a second time.
    #[test]
    fn a_file_let_go_of_while_something_else_holds_it_is_found_again_without_a_fetch() {
        let mut cache = FileCache::new();
        cache.file("data/system.sff");
        let request = cache.take_requests().remove(0);
        cache.complete(request, found(b"sprites"));
        let FileLookup::Ready(held_by_the_motif) = cache.file("data/system.sff") else {
            panic!("ready")
        };
        cache.release("data/system.sff");
        let FileLookup::Ready(again) = cache.file("data/system.sff") else {
            panic!("found again while the motif holds it")
        };
        assert!(
            again.same_bytes(&held_by_the_motif),
            "the same bytes, not a second copy"
        );
        assert!(cache.take_requests().is_empty(), "nothing fetched again");
        assert_eq!(cache.held_bytes(), b"sprites".len(), "held once more by the cache");
    }

    /// A sprite or sound file's reader keeps the bytes: its search says so, so the host may map
    /// the file; a mapped file is counted apart from what is held in memory.
    #[test]
    fn a_search_for_a_file_kept_asks_for_it_as_kept_and_its_mapping_is_counted_apart() {
        let mut cache = FileCache::new();
        let candidates = ["chars/kfm/kfm.snd".to_string()];
        assert!(matches!(cache.first_found_kept(&candidates), FirstFound::Pending));
        let request = cache.take_requests().remove(0);
        assert!(request.kept);
        assert!(!FileRequest::whole_file("chars/kfm/kfm.def", Necessity::Optional).kept);
        cache.complete(request, FileAnswer::Found(FileBytes::mapped(b"sounds".to_vec())));
        assert!(matches!(cache.first_found_kept(&candidates), FirstFound::Ready { .. }));
        assert_eq!(cache.held_bytes(), 0, "nothing read into memory");
        assert_eq!(cache.mapped_bytes(), b"sounds".len());
    }

    #[test]
    fn a_file_let_go_of_is_remembered_only_while_something_else_holds_it() {
        let mut cache = FileCache::new();
        for path in ["chars/kfm/kfm.cns", "chars/kfm/kfm.sff"] {
            cache.file(path);
            let request = cache.take_requests().remove(0);
            cache.complete(request, found(b"bytes"));
        }
        cache.release("chars/kfm/kfm.cns");
        assert!(!cache.files.contains_key("chars/kfm/kfm.cns"), "nothing else held it");
        let FileLookup::Ready(held_by_the_fight) = cache.file("chars/kfm/kfm.sff") else {
            panic!("ready")
        };
        cache.release("chars/kfm/kfm.sff");
        assert!(cache.files.contains_key("chars/kfm/kfm.sff"), "the fight holds it");
        drop(held_by_the_fight);
        cache.file("data/fight.def");
        let request = cache.take_requests().remove(0);
        cache.complete(request, found(b"[Files]"));
        cache.release("data/fight.def");
        assert!(
            cache.files.is_empty(),
            "forgotten once nothing held it: {:?}",
            cache.files.keys()
        );
    }

    #[test]
    fn releasing_keeps_what_is_known_to_be_missing() {
        let mut cache = FileCache::new();
        cache.file("data/missing.def");
        let request = cache.take_requests().remove(0);
        cache.complete(request, FileAnswer::NotFound);
        cache.release("data/missing.def");
        assert!(matches!(cache.file("data/missing.def"), FileLookup::Missing));
    }

    fn part(start: u64, bytes: &[u8], file_length: Option<u64>) -> FileAnswer {
        FileAnswer::FoundRange(RangeBytes {
            start,
            bytes: bytes.into(),
            file_length,
        })
    }

    const FILE: &str = "chars/kfm/kfm.sff";

    #[test]
    fn a_range_is_answered_from_what_an_earlier_read_fetched() {
        let mut cache = FileCache::new();
        let range = ByteRange::new(0, 28);
        assert!(matches!(
            cache.read_range(FILE, range, ReadAhead::Growing),
            RangeLookup::Pending
        ));
        let request = cache.take_requests().remove(0);
        assert_eq!(request.range, Some(ByteRange::new(0, FIRST_READ_AHEAD)));
        assert_eq!(cache.range_reads_in_flight(), 1);
        cache.complete(request, part(0, &[7; FIRST_READ_AHEAD as usize], None));
        assert_eq!(cache.range_reads_in_flight(), 0);
        let inside = ByteRange::new(512, 32);
        let RangeLookup::Ready(held) = cache.read_range(FILE, inside, ReadAhead::Growing) else {
            panic!("the first read holds it")
        };
        assert_eq!(held.part(inside).unwrap(), [7; 32]);
        assert!(cache.take_requests().is_empty(), "no second request");
    }

    #[test]
    fn a_read_elsewhere_in_the_file_keeps_what_going_through_it_fetched() {
        let mut cache = FileCache::new();
        cache.read_range(FILE, ByteRange::new(4096, 32), ReadAhead::Growing);
        let walk = cache.take_requests().remove(0);
        cache.complete(walk, part(4096, &[1; FIRST_READ_AHEAD as usize], None));
        let palette = ByteRange::new(100, 16);
        cache.read_range(FILE, palette, ReadAhead::None);
        let read = cache.take_requests().remove(0);
        cache.complete(read, part(100, &[2; 16], None));

        let ahead = ByteRange::new(5000, 32);
        assert!(!cache.would_request(FILE, ahead));
        let RangeLookup::Ready(held) = cache.read_range(FILE, ahead, ReadAhead::Growing) else {
            panic!("going through the file still holds it")
        };
        assert_eq!(held.part(ahead).unwrap(), [1; 32]);
        let RangeLookup::Ready(held) = cache.read_range(FILE, palette, ReadAhead::None) else {
            panic!("the same palette is still held")
        };
        assert_eq!(held.part(palette).unwrap(), [2; 16]);
        assert!(cache.take_requests().is_empty(), "nothing fetched again");

        cache.release_range(FILE);
        assert!(cache.would_request(FILE, ahead));
        assert!(cache.would_request(FILE, palette));
    }

    #[test]
    fn read_ahead_doubles_up_to_its_limit_and_only_when_asked() {
        let mut cache = FileCache::new();
        let mut start = 0;
        let mut lengths = Vec::new();
        for _ in 0..12 {
            cache.read_range(FILE, ByteRange::new(start, 32), ReadAhead::Growing);
            let request = cache.take_requests().remove(0);
            let length = request.range.unwrap().length;
            lengths.push(length);
            cache.complete(request, part(start, &vec![0; length as usize], None));
            start += length;
        }
        assert_eq!(lengths[0], FIRST_READ_AHEAD);
        assert_eq!(lengths[1], 2 * FIRST_READ_AHEAD);
        assert_eq!(*lengths.last().unwrap(), LARGEST_READ_AHEAD);

        cache.read_range(FILE, ByteRange::new(start, 32), ReadAhead::None);
        assert_eq!(cache.take_requests()[0].range, Some(ByteRange::new(start, 32)));
    }

    #[test]
    fn a_host_answering_with_the_whole_file_is_noticed_and_used_for_every_part() {
        let mut cache = FileCache::new();
        cache.read_range(FILE, ByteRange::new(0, 28), ReadAhead::None);
        assert!(!cache.host_ignores_ranges());
        let request = cache.take_requests().remove(0);
        cache.complete(request, part(0, &[1; 100], Some(100)));
        assert!(cache.host_ignores_ranges());
        let tail = ByteRange::new(90, 50);
        let RangeLookup::Ready(held) = cache.read_range(FILE, tail, ReadAhead::Growing) else {
            panic!("the file is held whole")
        };
        assert_eq!(held.part(tail).unwrap().len(), 10, "shortened at the file's end");
        assert!(matches!(
            cache.read_range(FILE, ByteRange::new(200, 4), ReadAhead::Growing),
            RangeLookup::PastEnd
        ));
        assert!(cache.take_requests().is_empty(), "nothing is fetched twice");
    }

    #[test]
    fn past_the_end_is_not_a_failure_and_is_remembered() {
        let mut cache = FileCache::new();
        let range = ByteRange::new(5000, 32);
        cache.read_range(FILE, range, ReadAhead::None);
        let request = cache.take_requests().remove(0);
        cache.complete(request, FileAnswer::PastEnd);
        assert!(matches!(
            cache.read_range(FILE, range, ReadAhead::None),
            RangeLookup::PastEnd
        ));
        assert!(cache.take_requests().is_empty());
    }

    #[test]
    fn answers_for_forgotten_files_are_thrown_away() {
        let mut cache = FileCache::new();
        cache.read_range(FILE, ByteRange::new(0, 28), ReadAhead::None);
        let request = cache.take_requests().remove(0);
        cache.forget_ranges();
        assert!(!cache.is_waiting());
        cache.complete(request, part(0, &[1; 28], None));
        assert!(!cache.is_waiting());
        assert_eq!(cache.range_reads_in_flight(), 0);
        assert!(matches!(
            cache.read_range(FILE, ByteRange::new(0, 28), ReadAhead::None),
            RangeLookup::Pending
        ));
    }

    #[test]
    fn an_answer_to_a_range_abandoned_on_its_way_is_discarded_unless_asked_for_again() {
        let mut cache = FileCache::new();
        let range = ByteRange::new(0, 28);
        for asked_again in [false, true] {
            cache.read_range(FILE, range, ReadAhead::None);
            let request = cache.take_requests().remove(0);
            cache.abandon_range(FILE);
            if asked_again {
                assert!(matches!(
                    cache.read_range(FILE, range, ReadAhead::None),
                    RangeLookup::Pending
                ));
                assert!(cache.take_requests().is_empty(), "it is on its way already");
            }
            cache.complete(request, part(0, &[1; 28], None));
            assert!(!cache.is_waiting());
            assert_eq!(cache.held_bytes(), if asked_again { 28 } else { 0 });
        }
    }

    #[test]
    fn a_reader_that_finishes_leaves_what_another_waits_for() {
        let mut cache = FileCache::new();
        cache.read_range(FILE, ByteRange::new(0, 28), ReadAhead::None);
        let request = cache.take_requests().remove(0);
        cache.release_range(FILE);
        cache.complete(request, part(0, &[1; 28], None));
        assert_eq!(cache.held_bytes(), 28);
    }

    #[test]
    fn releasing_a_range_keeps_the_read_ahead_but_drops_the_bytes() {
        let mut cache = FileCache::new();
        let range = ByteRange::new(0, 28);
        cache.read_range(FILE, range, ReadAhead::Growing);
        let request = cache.take_requests().remove(0);
        cache.complete(request, part(0, &[1; 4096], None));
        cache.release_range(FILE);
        cache.read_range(FILE, range, ReadAhead::Growing);
        assert_eq!(
            cache.take_requests()[0].range,
            Some(ByteRange::new(0, 2 * FIRST_READ_AHEAD))
        );
    }

    #[test]
    fn a_failure_can_be_forgotten_so_a_new_session_asks_again() {
        let mut cache = FileCache::new();
        cache.file("chars/kfm/kfm.def");
        let request = cache.take_requests().remove(0);
        cache.complete(request, FileAnswer::Failed("HTTP 500".to_string()));
        assert!(matches!(cache.file("chars/kfm/kfm.def"), FileLookup::Failed(_)));
        cache.forget_failures();
        assert!(matches!(cache.file("chars/kfm/kfm.def"), FileLookup::Pending));
    }
}
