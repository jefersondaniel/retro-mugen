# retro-mugen-engine-host

`retro-mugen-engine-host` connects the game in [retro-mugen-game](../retro-mugen-game/) to [retro-game-engine](https://jefersondaniel.com/retro-game-engine/), the engine that reads files, draws and plays sound on desktop, Android, the web and libretro.
Use it to run a M.U.G.E.N game inside a retro-game-engine program, or study it before connecting the game to another engine.

You supply a program that implements the engine's `Game` trait and calls these adapters once a frame. Every adapter uses retro-game-engine types. For another engine, depend on `retro-mugen-game` and write your own version of each module [listed below](#using-it-in-a-host).

## Add the crate

The engine's package is `rge-engine`, and its library is named `engine`. Use the version in the workspace's [Cargo.toml](../../Cargo.toml), so that your program and this crate share one copy.

```toml
[dependencies]
engine = { package = "rge-engine", version = "0.13.0" }
mugen-file-system = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
retro-mugen-engine-host = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## First example

The game never opens a file. It asks a `FileCache` for a path and asks again on a later frame. `FileFetcher` takes those requests to the engine and brings the answers back.

This program follows one request from `Pending` to `Ready`. It reads its own `Cargo.toml`, so run it with `cargo run` from your project's folder. It needs no window: `engine_reads_files` does what the engine does between two frames of a running program.

```rust
use engine::host::{serve_request, sources::DirectorySource, RuntimeBuilder, ServedSources};
use engine::{AssetPathCase, Assets, LoadChannels, LoadDeps};
use mugen_file_system::{FileCache, FileLookup};
use retro_mugen_engine_host::files::FileFetcher;

fn main() -> engine::Result<()> {
    let mut assets = RuntimeBuilder::new()?.take_assets()?;
    let channels = assets.load_channels().expect("nobody has taken the channels yet");
    let mut cache = FileCache::new();
    let mut fetcher = FileFetcher::default();

    // The first lookup makes the request.
    assert!(matches!(cache.file("Cargo.toml"), FileLookup::Pending));

    // One frame hands the request to the engine. A later one collects the answer.
    fetcher.update(&mut cache, &mut assets)?;
    engine_reads_files(&mut assets, &channels)?;
    fetcher.update(&mut cache, &mut assets)?;

    let FileLookup::Ready(bytes) = cache.file("Cargo.toml") else {
        panic!("Cargo.toml is in the current folder");
    };
    assert!(bytes.starts_with(b"[package]"));
    println!("Cargo.toml arrived: {} bytes", bytes.len());
    Ok(())
}

// Only for this example: in a running program, the engine does this.
fn engine_reads_files(assets: &mut Assets, channels: &LoadChannels) -> engine::Result<()> {
    let folder = DirectorySource::new(".", AssetPathCase::Exact);
    while let Ok(request) = channels.requests.try_recv() {
        let dependencies = LoadDeps::new(request.path.clone(), assets.dependency_requester());
        let answer = serve_request(&request, ServedSources::content(&folder), dependencies);
        channels.completions.send(answer)?;
    }
    assets.prepare()
}
```

In your program, the call is `files.update(&mut game.files, context.assets)?`, where `game` is a `RetroMugenGame` and `context` is the engine's `FrameContext`. The [file fetcher's test](tests/file_fetcher_reports.rs) also covers missing files and searches through several paths.

## Using it in a host

Each module does one part of the job. A host for another engine needs an answer for each row.

| Module | What it carries |
|---|---|
| [`files`](src/files.rs) | The game's file requests to the engine's loader, and the bytes, or the reason there are none, back. |
| [`input`](src/input.rs) | Keyboard and gamepad state to the `FrameInput` the game reads. It also decides which pad drives which player. |
| [`views`](src/views.rs) | The screen the game shows to layers, sprites and text in the engine. `Presentation` is the entry point. |
| [`images`](src/images.rs) | Decoded sprites, palettes and fonts to engine images. `views` uses it, and each screen has an atlas of its own. |
| [`audio`](src/audio.rs) | Requests to play, pan and stop sounds and music to engine playback. It unloads sounds no longer needed. |
| [`available_memory`](src/available_memory.rs) | How much memory the device has free, on Linux and Android, to plan the game's memory from. |
| [`rumble`](src/rumble.rs) | A fight's rumble request to the pad of the player it names. |
| [`saved_settings`](src/saved_settings.rs) | The player's options to and from the engine's storage, and whether each save succeeded. |
| [`move_catalogs`](src/move_catalogs.rs) | The work a fight needs done on its characters' moves to background workers, and the results back. |
| [`play_logs`](src/play_logs.rs) | Optional match records to the engine's storage, on desktop only. |

The [retro-mugen](../retro-mugen/) program puts them together. On an ordinary frame it does this:

1. Update `files` and `move_catalogs`, so finished work reaches the game.
2. Read the input and call `RetroMugenGame::update` with it and the elapsed time.
3. Carry out each `GameEvent` the update returns, such as a sound to play or a fight's images to prepare.
4. Update `audio`, which starts music that has loaded, then draw `RetroMugenGame::shown_screen` with `Presentation::show`.

It holds the game while images upload or a screen is being made. [program.rs](../retro-mugen/src/program.rs) has the whole frame, and [events.rs](../retro-mugen/src/events.rs) has the answer to every event. Those files also set the window size and quit the program. Online connections belong to [netplay-transport](../netplay-transport/).

## Limits

- **Fights need background workers.** Register `MoveCatalogWorker` in your `Game::workers`. When the engine can't run workers off the game's thread, the game says why and starts no fight.
- **The web build fetches one font.** Native builds contain both [bundled fonts](fonts/README.md). On the web, serve the Japanese one from `pkg/fonts/`, as [build.sh](../retro-mugen/web/build.sh) sets up.

## Further reading

- Open the Rust API from the checkout with `cargo doc -p retro-mugen-engine-host --open`. [Public modules](src/lib.rs)
- Learn the engine's `Game` trait, and how it runs on each platform. [retro-game-engine documentation](https://jefersondaniel.com/retro-game-engine/)
- Check what the game supports on each platform. [Supported games and platforms](https://jefersondaniel.com/retro-mugen/play/compatibility/)
- Start from the game itself, or find another part of the engine. [retro-mugen-game](../retro-mugen-game/) · [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. The fonts keep their own licences. [MIT licence](../../LICENSE) · [Font licences](fonts/README.md) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
