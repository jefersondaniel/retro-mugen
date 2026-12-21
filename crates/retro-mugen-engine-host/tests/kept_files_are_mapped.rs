//! A file whose bytes the game keeps, as a sprite or sound file's are, is mapped where the host
//! maps files; any other file is read into memory. Served from a folder as the desktop serves it.

use std::path::PathBuf;

use engine::host::{serve_request, RuntimeBuilder, ServedSources};
use engine::{AssetPathCase, LoadChannels, LoadDeps};
use mugen_file_system::{FileCache, FirstFound};
use retro_mugen_engine_host::files::FileFetcher;

const SPRITES: &[u8] = b"sprites kept for the fight";
const DEFINITION: &[u8] = b"[Files]";

/// A content folder with a sprite file and a definition, removed when dropped.
struct Content(PathBuf);

impl Content {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("retro-mugen-kept-files-are-mapped-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("kfm.sff"), SPRITES).unwrap();
        std::fs::write(path.join("kfm.def"), DEFINITION).unwrap();
        Self(path)
    }
}

impl Drop for Content {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_file_kept_is_mapped_and_a_file_read_once_is_read() {
    let content = Content::new();
    let source = engine_files::directory_source(&content.0, AssetPathCase::Exact);
    let mut runtime = RuntimeBuilder::new().unwrap();
    let mut assets = runtime.take_assets().unwrap();
    let channels: LoadChannels = assets.load_channels().unwrap();
    let mut cache = FileCache::new();
    let mut fetcher = FileFetcher::default();
    let kept = ["kfm.sff".to_string()];
    let read_once = ["kfm.def".to_string()];
    let _ = cache.first_found_kept(&kept);
    let _ = cache.first_found(&read_once);
    fetcher.update(&mut cache, &mut assets).unwrap();
    while let Ok(request) = channels.requests.try_recv() {
        let deps = LoadDeps::new(request.path.clone(), assets.dependency_requester());
        let completed = serve_request(&request, ServedSources::content(&source), deps);
        channels.completions.send(completed).unwrap();
    }
    assets.prepare().unwrap();
    fetcher.update(&mut cache, &mut assets).unwrap();

    let FirstFound::Ready { bytes: sprites, .. } = cache.first_found_kept(&kept) else {
        panic!("the sprite file arrived")
    };
    assert_eq!(&*sprites, SPRITES);
    assert!(sprites.is_mapped(), "the kept file is a mapping");
    let FirstFound::Ready { bytes: definition, .. } = cache.first_found(&read_once) else {
        panic!("the definition arrived")
    };
    assert_eq!(&*definition, DEFINITION);
    assert!(!definition.is_mapped(), "a file read once is read");
    assert_eq!(cache.mapped_bytes(), SPRITES.len());
    assert_eq!(
        cache.held_bytes(),
        DEFINITION.len(),
        "only what was read counts as held"
    );
}
