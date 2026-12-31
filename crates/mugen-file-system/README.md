# mugen-file-system

`mugen-file-system` keeps the files a M.U.G.E.N game has loaded, and a list of the ones your program still has to read.
Use it to write loading code that never waits for a file, so the same code runs over a disk, an archive or a web server.

Your program reads the files: this crate never opens one. You give it each file's bytes, and it answers every later request for that path from memory. It also knows the folders where M.U.G.E.N content expects a file to be found.

## Add the crate

Add this entry to your application's `Cargo.toml`.

```toml
[dependencies]
mugen-file-system = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## First example

`data/mugen.cfg` holds a game's settings. This program asks for it, plays the part of the host that reads it, and asks again. The first lookup is pending and the second has the bytes.

```rust
use mugen_file_system::{FileAnswer, FileCache, FileLookup};

fn main() {
    let mut files = FileCache::new();

    // Loading code asks for a file. The cache notes the request and answers at once.
    assert!(matches!(files.file("data/mugen.cfg"), FileLookup::Pending));

    // The host takes the new requests, reads each file and hands over its bytes.
    for request in files.take_requests() {
        assert_eq!(request.path, "data/mugen.cfg");
        let bytes = b"[Config]\nGameWidth = 640\n".to_vec();
        files.complete(request, FileAnswer::Found(bytes.into()));
    }

    // Loading code asks again, and the file is there.
    let FileLookup::Ready(bytes) = files.file("data/mugen.cfg") else {
        panic!("the host answered with the file");
    };
    assert_eq!(&bytes[..], b"[Config]\nGameWidth = 640\n");
}
```

`bytes` is a `FileBytes`, which reads as a `&[u8]`. Cloning it shares the bytes.

## Using it in a host

Keep one `FileCache` while the game runs. On each frame, let your loading code ask for what it needs, then answer the new requests. This function answers them from a folder on disk:

```rust
use mugen_file_system::{FileAnswer, FileCache, RangeBytes};
use std::{fs, io::ErrorKind, path::Path};

fn answer_requests(files: &mut FileCache, game_folder: &Path) {
    for request in files.take_requests() {
        let answer = match fs::read(game_folder.join(&request.path)) {
            // The request is for part of the file. The whole file is a valid answer.
            Ok(bytes) if request.range.is_some() => FileAnswer::FoundRange(RangeBytes {
                start: 0,
                file_length: Some(bytes.len() as u64),
                bytes: bytes.into(),
            }),
            Ok(bytes) => FileAnswer::Found(bytes.into()),
            Err(error) if error.kind() == ErrorKind::NotFound => FileAnswer::NotFound,
            Err(error) => FileAnswer::Failed(error.to_string()),
        };
        files.complete(request, answer);
    }
}
```

`fs::read` blocks. To keep drawing during a slow read, send the request to a thread or a web fetch, and call `complete` with that same request when the read ends.

### Find a file in several folders

A *screenpack* is the set of files that defines a game's menus. Its `system.def` can name `system.snd` without saying which folder holds it. `ContentPath` lists the places to try, and `first_found` requests them one at a time:

```rust
use mugen_file_system::{ContentPath, FileAnswer, FileCache, FirstFound};

let places = ContentPath::Motif { motif_folder: "data/mugen1" }.candidates("system.snd");
assert_eq!(places, ["data/mugen1/system.snd", "system.snd", "data/system.snd"]);

let mut files = FileCache::new();
while let FirstFound::Pending = files.first_found(&places) {
    for request in files.take_requests() {
        // This game has the file only in data/.
        let answer = match request.path.as_str() {
            "data/system.snd" => FileAnswer::Found(vec![1, 2, 3].into()),
            _ => FileAnswer::NotFound,
        };
        files.complete(request, answer);
    }
}
assert!(matches!(files.first_found(&places), FirstFound::Ready { path: "data/system.snd", .. }));
```

Answer `NotFound` only when the file isn't there, because it sends the search to the next folder. `Failed` stops the search, so a network error can't load the wrong file.

## Limits

- Paths start at the game folder, use `/` and are case-sensitive. Windows and macOS usually ignore case when they open a file, so a wrong name can work there and fail on Linux or the web.
- The cache keeps every whole file until you call `release` with its path.
- It remembers missing and failed files too. Call `forget_failures` to let failed whole files be requested again.

## Further reading

- Open the Rust API from the checkout with `cargo doc -p mugen-file-system --open`. It covers reading part of a file, memory-mapped files and reports of missing files. [Public exports](src/lib.rs)
- Read where a screenpack's files are looked for. [Search order](https://jefersondaniel.com/retro-mugen/reference/screenpacks/system-def/#where-the-engine-looks-for-files)
- See a complete host that reads files through a game engine. [retro-mugen-engine-host](../retro-mugen-engine-host/)
- Read the text or the sprites in the bytes you loaded, or find another part of the engine. [mugen-text](../mugen-text/) · [mugen-sprites](../mugen-sprites/) · [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
