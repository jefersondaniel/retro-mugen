//! Fetches the files that loading code asked the [`FileCache`] for, through
//! the engine's asynchronous loads (a disk thread on desktop, `fetch()` on
//! the web).

use engine::prelude::*;
use engine::AssetNotFound;
use engine::AssetRangePastEnd;
use mugen_file_system::{FileAnswer, FileBytes, FileCache, FileRequest, Necessity, RangeBytes};

/// Requests sent to the engine and not answered yet.
#[derive(Default)]
pub struct FileFetcher {
    in_flight: Vec<Fetch>,
}

/// A request and the engine load reading it.
struct Fetch {
    request: FileRequest,
    asset: BinaryAsset,
}

impl FileFetcher {
    /// Starts the cache's new requests and stores every finished one.
    pub fn update(&mut self, cache: &mut FileCache, assets: &mut Assets) -> anyhow::Result<()> {
        for request in cache.take_requests() {
            let asset = load(assets, &request);
            self.in_flight.push(Fetch { request, asset });
        }
        let mut index = 0;
        while index < self.in_flight.len() {
            match answer(&self.in_flight[index], assets)? {
                Some(answer) => {
                    let Fetch { request, asset } = self.in_flight.swap_remove(index);
                    // Ignore errors: the handle may already be gone.
                    let _ = assets.unload_binary(asset);
                    cache.complete(request, answer);
                }
                None => index += 1,
            }
        }
        Ok(())
    }
}

/// Starts the engine load for `request`. An optional request is one place a
/// search looks in: the engine logs no warning when the file isn't there, and
/// the search reports its outcome instead. Every other failure still warns.
fn load(assets: &mut Assets, request: &FileRequest) -> BinaryAsset {
    let path = &request.path;
    match (request.range, request.necessity) {
        (Some(range), Necessity::Required) => assets.load_binary_range(path, range.start..range.end()),
        (Some(range), Necessity::Optional) => assets.load_optional_binary_range(path, range.start..range.end()),
        // A file whose bytes are kept is mapped where the host can: the system reads its pages
        // in as they are touched. The game never writes these files, as a mapping requires.
        (None, Necessity::Required) if request.kept => assets.load_binary_mapped(path),
        (None, Necessity::Optional) if request.kept => assets.load_optional_binary_mapped(path),
        (None, Necessity::Required) => assets.load_binary(path),
        (None, Necessity::Optional) => assets.load_optional_binary(path),
    }
}

/// The answer to a fetch, once the engine has finished it.
fn answer(fetch: &Fetch, assets: &mut Assets) -> anyhow::Result<Option<FileAnswer>> {
    let path = &fetch.request.path;
    match assets.binary_status(fetch.asset)? {
        ResourceStatus::Loading | ResourceStatus::Installing => Ok(None),
        // The engine hands its buffer over, and the cache keeps that very buffer: nothing is
        // copied.
        ResourceStatus::Ready if fetch.request.range.is_some() => {
            Ok(Some(match assets.take_binary_range(fetch.asset) {
                Ok(read) => {
                    let (start, file_length) = (read.start, read.file_length);
                    FileAnswer::FoundRange(RangeBytes {
                        start,
                        bytes: FileBytes::from(read.bytes),
                        file_length,
                    })
                }
                Err(error) => FileAnswer::Failed(format!("reading {path}: {error:#}")),
            }))
        }
        ResourceStatus::Ready => Ok(Some(match assets.take_binary_mapped(fetch.asset) {
            Ok(bytes) => FileAnswer::Found(file_bytes(bytes)),
            Err(error) => FileAnswer::Failed(format!("reading {path}: {error:#}")),
        })),
        // Only a file that isn't there may send a search on to its next
        // candidate; any other failure stops it.
        ResourceStatus::Failed | ResourceStatus::Stale => Ok(Some(match assets.binary_error(fetch.asset) {
            Ok(Some(error)) if error.is::<AssetNotFound>() => FileAnswer::NotFound,
            Ok(Some(error)) if error.is::<AssetRangePastEnd>() => FileAnswer::PastEnd,
            Ok(Some(error)) => FileAnswer::Failed(format!("{error:#}")),
            _ => FileAnswer::Failed(format!("the engine could not load {path}")),
        })),
    }
}

/// A whole file as the engine loaded it, as the cache keeps it: the engine's mapping, or the
/// buffer it read the file into, not a copy. The one place the engine's whole-file bytes
/// become the game's.
fn file_bytes(engine_bytes: engine::FileBytes) -> FileBytes {
    match engine_bytes.is_mapped() {
        true => FileBytes::mapped(engine_bytes),
        false => FileBytes::new(engine_bytes),
    }
}
