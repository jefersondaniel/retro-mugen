//! What the engine warns of while the file fetcher answers the cache: nothing for the places
//! a search passes, once for a required file that isn't there, and for every failure that isn't
//! a missing file. One test, as the process has one logger.

use std::path::PathBuf;
use std::sync::Mutex;

use engine::host::sources::DirectorySource;
use engine::host::{serve_request, RuntimeBuilder, ServedSources};
use engine::log::{Level, Log, Metadata, Record};
use engine::prelude::*;
use engine::{AssetPathCase, LoadChannels, LoadDeps};
use mugen_file_system::{FileCache, FileLookup, FirstFound};
use retro_mugen_engine_host::files::FileFetcher;

/// Keeps the warnings logged.
struct Warnings(Mutex<Vec<String>>);

impl Warnings {
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

impl Log for Warnings {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &Record<'_>) {
        if record.level() == Level::Warn {
            self.0.lock().unwrap().push(record.args().to_string());
        }
    }

    fn flush(&self) {}
}

static WARNINGS: Warnings = Warnings(Mutex::new(Vec::new()));

/// A content folder with `data/fight.def`, removed when dropped.
struct Content(PathBuf);

impl Content {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("retro-mugen-file-fetcher-reports-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(path.join("data")).unwrap();
        std::fs::write(path.join("data/fight.def"), b"[Files]").unwrap();
        Self(path)
    }
}

impl Drop for Content {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The cache, the fetcher and the engine loads between them, answered from a folder.
struct Host {
    _content: Content,
    source: DirectorySource,
    cache: FileCache,
    fetcher: FileFetcher,
    assets: Assets,
    channels: LoadChannels,
    _runtime: RuntimeBuilder,
}

impl Host {
    fn new() -> Self {
        let content = Content::new();
        let source = DirectorySource::new(&content.0, AssetPathCase::Exact);
        let mut runtime = RuntimeBuilder::new().unwrap();
        let mut assets = runtime.take_assets().unwrap();
        let channels = assets.load_channels().unwrap();
        Self {
            _content: content,
            source,
            cache: FileCache::new(),
            fetcher: FileFetcher::default(),
            assets,
            channels,
            _runtime: runtime,
        }
    }

    /// One frame: the fetcher sends what the cache asks for, the engine reads it, and the
    /// fetcher hands the answers back.
    fn frame(&mut self) {
        self.fetcher.update(&mut self.cache, &mut self.assets).unwrap();
        while let Ok(request) = self.channels.requests.try_recv() {
            let deps = LoadDeps::new(request.path.clone(), self.assets.dependency_requester());
            let completed = serve_request(&request, ServedSources::content(&self.source), deps);
            self.channels.completions.send(completed).unwrap();
        }
        self.assets.prepare().unwrap();
        self.fetcher.update(&mut self.cache, &mut self.assets).unwrap();
    }

    fn search<'a>(&mut self, candidates: &'a [String]) -> FirstFound<'a> {
        for _ in 0..candidates.len() + 1 {
            if !matches!(self.cache.first_found(candidates), FirstFound::Pending) {
                break;
            }
            self.frame();
        }
        self.cache.first_found(candidates)
    }

    fn file(&mut self, path: &str, lookup: impl Fn(&mut FileCache, &str) -> FileLookup) -> FileLookup {
        lookup(&mut self.cache, path);
        self.frame();
        lookup(&mut self.cache, path)
    }
}

#[test]
fn only_required_files_and_failures_other_than_a_missing_file_warn() {
    engine::log::set_logger(&WARNINGS).unwrap();
    engine::log::set_max_level(engine::log::LevelFilter::Debug);
    let mut host = Host::new();

    let found_later = ["data/skin/fight.def".to_string(), "data/fight.def".to_string()];
    assert!(matches!(
        host.search(&found_later),
        FirstFound::Ready {
            path: "data/fight.def",
            ..
        }
    ));
    assert_eq!(
        WARNINGS.take(),
        Vec::<String>::new(),
        "a miss then a find warns of nothing"
    );

    let found_nowhere = ["data/skin/fight.snd".to_string(), "data/fight.snd".to_string()];
    assert!(matches!(host.search(&found_nowhere), FirstFound::Missing));
    assert_eq!(
        WARNINGS.take(),
        Vec::<String>::new(),
        "the search reports it, not the engine"
    );
    host.cache
        .report_left_out(&found_nowhere, || "the fight screen's sounds".to_string());
    let reported = host.cache.take_missing_files();
    assert_eq!(reported.len(), 1);
    assert!(reported[0].to_string().contains("data/skin/fight.snd, data/fight.snd"));

    assert!(matches!(
        host.file("data/system.def", FileCache::file),
        FileLookup::Missing
    ));
    let warnings = WARNINGS.take();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("data/system.def"), "{warnings:?}");

    // A folder where a file was looked for is not a missing file: it still warns.
    assert!(matches!(
        host.file("data", FileCache::optional_file),
        FileLookup::Failed(_)
    ));
    assert_eq!(WARNINGS.take().len(), 1);
}
