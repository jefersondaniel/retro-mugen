//! [`FileStep`]: finds one file among its search paths and reads it with
//! its [`FileFormat`].

use mugen_file_system::{FileCache, FirstFound};

use super::{FileFormat, LoadError, LoadStep, Progress};

/// What to do when a file can't be used: it is missing, or it is broken.
/// A failed fetch is always an error, whatever the policy: the file may
/// exist.
///
/// Whichever it is, a missing file is reported once, by its search, with
/// every place looked in: as the error, as a file left out, or by the
/// owner's fallback. The host reports none of the places a search passes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WhenMissing {
    /// Loading stops with an error, which says where the file was looked for.
    Fail,
    /// The file is left out, and whatever needs it does without it. A missing
    /// one is reported as left out.
    Skip,
    /// The file is left out, and whatever needs it uses something else in its
    /// place and tells of that itself, so the search reports nothing (a
    /// TrueType file's stand-in font).
    Fallback,
}

impl WhenMissing {
    /// What a file that can't be used, for the reason in `error`, turns
    /// into: an error, or nothing.
    pub fn apply<T>(self, error: LoadError) -> Result<Option<T>, LoadError> {
        match self {
            WhenMissing::Fail => Err(error),
            WhenMissing::Skip | WhenMissing::Fallback => Ok(None),
        }
    }
}

/// A file a screen needs: where to look for it, and what to do without it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileNeed {
    /// What the file is, for error messages.
    pub what: String,
    /// The paths to try, in order. Worked out once, from the search paths
    /// of where the file is named.
    pub candidates: Vec<String>,
    pub when_missing: WhenMissing,
}

impl FileNeed {
    pub fn new(what: impl Into<String>, candidates: Vec<String>, when_missing: WhenMissing) -> Self {
        Self {
            what: what.into(),
            candidates,
            when_missing,
        }
    }

    fn missing(&self) -> LoadError {
        LoadError::Missing {
            what: self.what.clone(),
            candidates: self.candidates.clone(),
        }
    }
}

/// Loads one file: the first of its candidates that exists, read with the
/// format `F`. Its output is `None` when no file is named, or when the file
/// can't be used and its need says [`WhenMissing::Skip`].
pub struct FileStep<F: FileFormat> {
    need: Option<FileNeed>,
    format: F,
}

impl<F: FileFormat> FileStep<F> {
    pub fn new(need: Option<FileNeed>, format: F) -> Self {
        Self { need, format }
    }

    /// The paths this step tries.
    pub fn candidates(&self) -> &[String] {
        self.need.as_ref().map_or(&[], |need| &need.candidates)
    }

    pub fn when_missing(&self) -> WhenMissing {
        self.need.as_ref().map_or(WhenMissing::Skip, |need| need.when_missing)
    }
}

impl<F: FileFormat> LoadStep for FileStep<F> {
    type Output = Option<F::Output>;

    fn poll(&mut self, files: &mut FileCache) -> Result<Progress<Option<F::Output>>, LoadError> {
        let Some(need) = &self.need else {
            return Ok(Progress::Done(None));
        };
        let found = match F::KEEPS_BYTES {
            true => files.first_found_kept(&need.candidates),
            false => files.first_found(&need.candidates),
        };
        let (path, bytes) = match found {
            FirstFound::Pending => return Ok(Progress::Waiting),
            FirstFound::Missing => {
                if need.when_missing == WhenMissing::Skip {
                    files.report_left_out(&need.candidates, || need.what.clone());
                }
                return need.when_missing.apply(need.missing()).map(Progress::Done);
            }
            FirstFound::Failed { path, reason } => {
                return Err(LoadError::FetchFailed {
                    path: path.to_string(),
                    reason,
                })
            }
            FirstFound::Ready { path, bytes } => (path, bytes),
        };
        let read = self.format.read(path, bytes);
        if !F::KEEPS_BYTES {
            files.release(path);
        }
        match read {
            Ok(output) => Ok(Progress::Done(Some(output))),
            Err(reason) => {
                let broken = LoadError::Broken {
                    path: path.to_string(),
                    reason,
                };
                need.when_missing.apply(broken).map(Progress::Done)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use mugen_file_system::{FileAnswer, FileRequest, MissingFile, Necessity};
    use mugen_text::TextFile;

    use super::*;
    use crate::loading::TextFormat;

    const SKIN: &str = "data/skin/fight.def";
    const DATA: &str = "data/fight.def";

    fn step(when_missing: WhenMissing) -> FileStep<TextFormat> {
        let candidates = vec![SKIN.to_string(), DATA.to_string()];
        FileStep::new(
            Some(FileNeed::new("the fight screen", candidates, when_missing)),
            TextFormat,
        )
    }

    /// Polls `step` until it ends, the host answering each request with `answer` of its path;
    /// returns the outcome and every request made.
    fn run(
        step: &mut FileStep<TextFormat>,
        files: &mut FileCache,
        answer: impl Fn(&str) -> FileAnswer,
    ) -> (Result<Option<TextFile>, LoadError>, Vec<FileRequest>) {
        let mut requests = Vec::new();
        loop {
            match step.poll(files) {
                Ok(Progress::Waiting) => {}
                Ok(Progress::Done(output)) => return (Ok(output), requests),
                Err(error) => return (Err(error), requests),
            }
            for request in files.take_requests() {
                let answered = answer(&request.path);
                requests.push(request.clone());
                files.complete(request, answered);
            }
        }
    }

    fn found_in_data(path: &str) -> FileAnswer {
        if path == DATA {
            FileAnswer::Found(b"[Files]".as_slice().into())
        } else {
            FileAnswer::NotFound
        }
    }

    const EVERY_POLICY: [WhenMissing; 3] = [WhenMissing::Fail, WhenMissing::Skip, WhenMissing::Fallback];

    #[test]
    fn a_miss_then_a_find_reports_nothing_and_asks_only_optionally() {
        for when_missing in EVERY_POLICY {
            let mut files = FileCache::new();
            let (read, requests) = run(&mut step(when_missing), &mut files, found_in_data);
            assert!(matches!(read, Ok(Some(_))), "{when_missing:?}");
            assert_eq!(requests.len(), 2);
            assert!(requests.iter().all(|request| request.necessity == Necessity::Optional));
            assert!(files.take_missing_files().is_empty(), "{when_missing:?}");
        }
    }

    #[test]
    fn a_skipped_file_found_nowhere_is_reported_once_with_every_place() {
        let mut files = FileCache::new();
        let (read, _) = run(&mut step(WhenMissing::Skip), &mut files, |_| FileAnswer::NotFound);
        assert!(matches!(read, Ok(None)));
        assert_eq!(
            files.take_missing_files(),
            [MissingFile::LeftOut {
                what: "the fight screen".to_string(),
                looked_for: vec![SKIN.to_string(), DATA.to_string()],
            }]
        );
        let (again, requests) = run(&mut step(WhenMissing::Skip), &mut files, |_| FileAnswer::NotFound);
        assert!(matches!(again, Ok(None)));
        assert!(requests.is_empty(), "the misses are remembered");
        assert!(files.take_missing_files().is_empty(), "the same search says it once");
    }

    #[test]
    fn a_required_file_found_nowhere_is_one_error_with_every_place() {
        let mut files = FileCache::new();
        let (read, _) = run(&mut step(WhenMissing::Fail), &mut files, |_| FileAnswer::NotFound);
        let Err(error) = read else {
            panic!("the file is required")
        };
        assert_eq!(
            error.to_string(),
            "the fight screen is missing; looked for data/skin/fight.def, data/fight.def"
        );
        assert!(files.take_missing_files().is_empty(), "the error is the report");
    }

    #[test]
    fn a_fallback_found_nowhere_is_left_to_its_owner_to_tell() {
        let mut files = FileCache::new();
        let (read, _) = run(&mut step(WhenMissing::Fallback), &mut files, |_| FileAnswer::NotFound);
        assert!(matches!(read, Ok(None)));
        assert!(files.take_missing_files().is_empty());
    }

    #[test]
    fn a_failed_fetch_ends_the_search_whatever_the_policy() {
        for when_missing in EVERY_POLICY {
            let mut files = FileCache::new();
            let (read, requests) = run(&mut step(when_missing), &mut files, |_| {
                FileAnswer::Failed("permission denied".to_string())
            });
            assert!(
                matches!(&read, Err(LoadError::FetchFailed { path, .. }) if path == SKIN),
                "{when_missing:?}: {read:?}"
            );
            assert_eq!(requests.len(), 1, "the next place is never tried");
        }
    }
}
