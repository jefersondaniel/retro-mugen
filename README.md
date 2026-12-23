<p align="center">
  <a href="https://jefersondaniel.com/retro-mugen/">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/src/assets/brand/readme-logo-dark.png">
      <img src="docs/src/assets/brand/readme-logo-light.png" alt="RetroMugen" width="480">
    </picture>
  </a>
</p>

retro-mugen is a fighting game engine written in Rust. It runs games made for M.U.G.E.N 1.1.

**[Try the demo in your browser](https://jefersondaniel.com/retro-mugen/demo/)**

Play against the computer, a second player on the same device or
[someone online](https://jefersondaniel.com/retro-mugen/play/online/).
The computer learns each character's moves from its files and learns your habits as you fight.

## Play your own game

retro-mugen ships no M.U.G.E.N content. You can start with a game folder containing
`data/mugen.cfg`, or a `.zip`, `.7z` or `.rar` archive. The packer prepares a copy and
leaves your original game unchanged.

- [Run your game](https://jefersondaniel.com/retro-mugen/play/) on desktop, in a browser or in RetroArch.
- [Check what works](https://jefersondaniel.com/retro-mugen/play/compatibility/) on each platform and where retro-mugen differs from M.U.G.E.N 1.1.
- [Learn the controls](https://jefersondaniel.com/retro-mugen/play/controls/) or change them for your keyboard or gamepad.

## Edit a game

[See how a game fits together](https://jefersondaniel.com/retro-mugen/edit/), then
[add a character](https://jefersondaniel.com/retro-mugen/edit/add-a-character/) or
[make a stage from one picture](https://jefersondaniel.com/retro-mugen/edit/make-a-stage/).

Use the [reference](https://jefersondaniel.com/retro-mugen/reference/) to look up a file,
setting, state controller or trigger.

## Build from source

Install [Rust](https://rustup.rs/) and run the commands below from the repository's root.
A regular clone is enough. Cargo downloads the host engine, retro-game-engine, from crates.io
as [`rge-engine`](https://crates.io/crates/rge-engine).

### Desktop

On Linux, install the ALSA and udev development packages first.

The first command packs your game into a new folder. The second builds retro-mugen and
starts that copy. Replace the two paths with yours.

```sh
cargo run -p retro-mugen-packer --release -- import ~/games/MyGame ~/games/MyGame-packed
cargo run -p retro-mugen --release --features native -- --content ~/games/MyGame-packed
```

The [packer](crates/retro-mugen-packer/README.md) corrects differences in capitalisation
where it can. Check its report if a character, stage or sound is missing.

### Web

Install the `wasm32-unknown-unknown` target and the version of `wasm-bindgen-cli` that
matches `wasm-bindgen` in `Cargo.lock`.

```sh
crates/retro-mugen/web/build.sh
```

[Run the web build](https://jefersondaniel.com/retro-mugen/play/#play-in-a-browser)
with the included server, which supports HTTP `Range` requests. Fights need Web Workers.

### Libretro

```sh
cargo build -p retro-mugen --release --features libretro --lib
```

[Load the core in RetroArch](https://jefersondaniel.com/retro-mugen/play/#play-in-retroarch)
or another frontend with an OpenGL or OpenGL ES video driver.

### Android

The native Android build produces a library. The repository has no step that packages it
into an APK.

Install the Android SDK and NDK. Set `ANDROID_HOME` and `ANDROID_NDK_HOME` as described
by [`rge-cli`](https://crates.io/crates/rge-cli). Use the same version of `rge-cli` as
`rge-engine` in `Cargo.lock`. The 32-bit target below requires NEON.

```sh
rustup target add thumbv7neon-linux-androideabi
cargo install rge-cli --version 0.11.1 --locked
cargo rge android-cargo build --release \
  --target thumbv7neon-linux-androideabi -p retro-mugen --features native --lib
```

`cargo rge android-cargo` sets up the NDK for the build. `cargo rge apk` expects a game's
own assets. If you package a game yourself, store `.sff` files uncompressed with
`--no-compress sff`. Otherwise, each seek decompresses the file from the beginning.

## Test

Run `cargo fmt` to format the code and `cargo test --workspace` to run the tests.

Unit tests build small files in memory. [Test content](test-content/README.md) includes
a screenpack with animated backgrounds.

Tests that need the original M.U.G.E.N game files skip them when `RETRO_MUGEN_CONTENT`
is unset. To include those tests, point it at the folder with the stock game files.

```sh
RETRO_MUGEN_CONTENT=/path/to/mugen cargo test --workspace
```

To make the tests in `mugen-ai` and `retro-mugen-game` fail if the folder is not specified,
set `RETRO_MUGEN_REQUIRE_CONTENT` too.

```sh
RETRO_MUGEN_REQUIRE_CONTENT=1 RETRO_MUGEN_CONTENT=/path/to/mugen \
  cargo test -p mugen-ai -p retro-mugen-game
```

To compare partial and whole reads of sprite files from another folder, run

```sh
RETRO_MUGEN_EXTRA_CONTENT=/path/to/characters \
  cargo test -p mugen-sprites --test partial_reads
```

### Play logs

On desktop, add `--play-logs` after the game folder to record matches and study how the
computer played. [Play logs](https://jefersondaniel.com/retro-mugen/host/play-logs/)
explains where to find the files, what they contain and what to check before sharing them.

## Find your way around the code

Read [AGENTS.md](AGENTS.md) before making a change. [Cargo.toml](Cargo.toml) defines the
workspace. Its crates live in [crates/](crates/).

- The `mugen-*` crates read and run M.U.G.E.N data without depending on the host engine.
  [mugen-ai](crates/mugen-ai/README.md) implements the computer players.
- [retro-mugen-game](crates/retro-mugen-game/) runs the game.
  [retro-mugen-engine-host](crates/retro-mugen-engine-host/) connects it to the host engine.
  [retro-mugen](crates/retro-mugen/) starts the program on each platform.
- The [netplay crates](crates/netplay/README.md) and [lobby service](crates/lobby-service/README.md)
  handle online play. The [test bot](crates/retro-mugen-bot/README.md) plays online without a window.

The [documentation site](docs/README.md) lives in `docs/`. The
[reference generator](crates/generate-reference-docs/) builds the state controller and
trigger pages from comments in the code.

## Licence

retro-mugen uses the [MIT licence](LICENSE). The [bundled fonts](crates/retro-mugen-engine-host/fonts/)
keep their own licences.

Parts of the game logic follow Ikemen-GO. [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)
contains its licence and those of the Rust crates the programs use. After changing
`Cargo.lock`, run `scripts/list-third-party-licences.sh` to refresh the Rust crate notices.

M.U.G.E.N is a trademark of Elecbyte. retro-mugen is an independent project.
