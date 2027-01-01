# Contributing to retro-mugen

This guide is for people who work with the code. To play a game, you only need the
[README](README.md).

- [Build from source](#build-from-source)
- [Test](#test)
- [Explore the code](#explore-the-code)
- [Open a pull request](#open-a-pull-request)
- [Use a crate in your own project](#use-a-crate-in-your-own-project)
- [Releases](#releases)

## Build from source

Install [Rust](https://rustup.rs/), then clone the repository and open its folder:

```sh
git clone https://github.com/jefersondaniel/retro-mugen.git
cd retro-mugen
```

Run every command below from there. Cargo downloads the host engine, retro-game-engine, from
crates.io as [`rge-engine`](https://crates.io/crates/rge-engine).

### Desktop

The desktop version runs on Linux, Windows and macOS. On Linux, install the ALSA and udev
development packages first. On Debian and Ubuntu, they are `libasound2-dev` and `libudev-dev`.

**1. Pack your game.** Replace `~/games/MyGame` with your game folder or archive.
Choose a new folder for the packed copy.

```sh
cargo run -p retro-mugen-packer \
  --release -- import \
  ~/games/MyGame \
  ~/games/MyGame-packed
```

The [packer](crates/retro-mugen-packer/README.md) corrects differences between uppercase
and lowercase letters in file paths where it can. Check its report if a character, stage
or sound is missing.

**2. Start the packed game.** Use the folder you chose in the first step.

```sh
cargo run -p retro-mugen \
  --release --features native -- \
  --content ~/games/MyGame-packed
```

These examples use a Linux or macOS terminal. The
[packing guide](https://jefersondaniel.com/retro-mugen/play/pack/) also gives the Windows commands.

<details>
<summary><strong>Build for the web, libretro, Android, Allwinner H133 or PlayStation Vita</strong></summary>

### Web

Install the `wasm32-unknown-unknown` target. Look up the version of `wasm-bindgen` in
`Cargo.lock` and install the same version of `wasm-bindgen-cli`.

This script builds the web version.

```sh
crates/retro-mugen/web/build.sh
```

[Run the web build](https://jefersondaniel.com/retro-mugen/host/publish-a-game/#make-a-web-page)
with the included server, which supports HTTP `Range` requests. The browser needs
Web Workers to start a fight.

### Libretro

Build the core for a frontend with an OpenGL or OpenGL ES video driver.

```sh
cargo build -p retro-mugen \
  --release --features libretro \
  --lib
```

The core is in `target/release`: `libretro_mugen.so` on Linux, `libretro_mugen.dylib` on macOS and
`retro_mugen.dll` on Windows. Rename it to `retro_mugen_libretro`, and keep its ending. Copy
[retro_mugen_libretro.info](crates/retro-mugen/libretro/retro_mugen_libretro.info) to RetroArch's core
information folder to show the core's name.

Start a packed game that has an `.rge` file, without installing the core. Run the command for your
system in `target/release`.

On Linux:

```sh
retroarch -L ./retro_mugen_libretro.so \
  ~/games/MyGame-packed/MyGame.rge
```

On macOS, with RetroArch in the Applications folder:

```sh
/Applications/RetroArch.app/Contents/MacOS/RetroArch \
  -L ./retro_mugen_libretro.dylib \
  ~/games/MyGame-packed/MyGame.rge
```

On Windows, in PowerShell, with the folder where you installed RetroArch:

```powershell
& "C:\RetroArch-Win64\retroarch.exe" -L .\retro_mugen_libretro.dll "C:\Games\MyGame-packed\MyGame.rge"
```

RetroArch from Flatpak on Linux also needs access to both folders:

```sh
flatpak run --filesystem="$HOME/games/MyGame-packed" --filesystem="$PWD" \
  org.libretro.RetroArch \
  -L "$PWD/retro_mugen_libretro.so" "$HOME/games/MyGame-packed/MyGame.rge"
```

[Play in RetroArch](https://jefersondaniel.com/retro-mugen/play/retroarch/) explains the `.rge` file and how
to install the core.

### Android

This script builds an app that contains a packed game. Give each game its own app id.

```sh
scripts/package-android-app.sh \
  ~/games/MyGame-packed MyGame.apk \
  --app-id com.example.mygame \
  --label "My Game"
```

It needs the Android SDK and NDK, a JDK, two Rust targets and
[`rge-cli`](https://crates.io/crates/rge-cli), at the version of `rge-engine` in `Cargo.lock`.
Set `ANDROID_HOME` and `ANDROID_NDK_HOME` as `rge-cli` describes.

```sh
rustup target add \
  thumbv7neon-linux-androideabi \
  aarch64-linux-android
cargo install rge-cli \
  --version 0.14.0 --locked
```

### Allwinner H133

The [retro-mugen-h133](crates/retro-mugen-h133/) crate is the program for devices with this chip,
which have no graphics processor. The
[Compile programs](.github/workflows/compile-programs.yml) workflow contains its build.

### PlayStation Vita

The [retro-mugen-vita](crates/retro-mugen-vita/) crate is the experimental app for this console. Its
README has the build. It is a workspace of its own, so commands for the whole workspace leave it
out. When you raise the version of `rge-engine`, raise `rge-vita` to the same one in its
[Cargo.toml](crates/retro-mugen-vita/Cargo.toml) too, and keep the `=` before it.

</details>

## Test

Run `cargo fmt` to format the code and `cargo test --workspace` to run the tests, which include the
examples in the documentation. If you changed the comments of a state controller or a trigger, `cargo
test -p generate-reference-docs` checks them alone.

Unit tests create small files in memory. The repository also includes
[test content](test-content/README.md), such as a screenpack with animated backgrounds.

Some tests need the original M.U.G.E.N game files. By default, those tests skip their
checks if you haven't set `RETRO_MUGEN_CONTENT`.

<details>
<summary><strong>Test with a M.U.G.E.N game or a folder of sprites</strong></summary>

**Run the tests with the original game files.** Set `RETRO_MUGEN_CONTENT` to the
folder that contains the stock M.U.G.E.N game.

```sh
RETRO_MUGEN_CONTENT=/path/to/mugen \
  cargo test --workspace
```

**Require the game files.** With `RETRO_MUGEN_REQUIRE_CONTENT` set, the tests in
`mugen-ai` and `retro-mugen-game` that need those files fail if you leave
`RETRO_MUGEN_CONTENT` unset.

```sh
RETRO_MUGEN_REQUIRE_CONTENT=1 \
RETRO_MUGEN_CONTENT=/path/to/mugen \
  cargo test -p mugen-ai \
  -p retro-mugen-game
```

**Check another folder of sprite files.** The following tests read each file in parts
and compare the results with what they get from reading the whole file.

```sh
RETRO_MUGEN_EXTRA_CONTENT=/path/to/characters \
  cargo test -p mugen-sprites \
  --test partial_reads
```

</details>

### Play logs

To study how the computer played, add `--play-logs` after the game folder in the desktop
command. The [play log guide](https://jefersondaniel.com/retro-mugen/host/play-logs/)
shows where to find the recordings, what they contain and what to check before sharing them.

## Explore the code

retro-mugen is a Rust workspace. [Cargo.toml](Cargo.toml) defines it, and its crates live in
[crates/](crates/). Each crate has a README with an example. The `mugen-*` crates read and run game
data without the host engine.

| To do this | Start with |
|---|---|
| Read the pictures of a character or a screen (`.sff`) | [mugen-sprites](crates/mugen-sprites/) |
| Read and play animations (`.air`) | [mugen-animations](crates/mugen-animations/) |
| Read sounds (`.snd`) | [mugen-sounds](crates/mugen-sounds/) |
| Read fonts and lay out text | [mugen-fonts](crates/mugen-fonts/) |
| Read any other M.U.G.E.N text file | [mugen-text](crates/mugen-text/) |
| Load a character | [mugen-characters](crates/mugen-characters/) |
| Recognise a character's button motions (`.cmd`) | [mugen-commands](crates/mugen-commands/) |
| Read a character's states, or evaluate a trigger | [mugen-states](crates/mugen-states/), [mugen-expressions](crates/mugen-expressions/) |
| Load a stage and move its camera and background | [mugen-stages](crates/mugen-stages/), [mugen-backgrounds](crates/mugen-backgrounds/) |
| Run a fight, tick by tick | [mugen-fight](crates/mugen-fight/) |
| Add computer players | [mugen-ai](crates/mugen-ai/) |
| Read a screenpack and run its menus | [mugen-screens](crates/mugen-screens/), [mugen-elements](crates/mugen-elements/) |
| Read the game's settings (`mugen.cfg`) | [mugen-config](crates/mugen-config/) |
| Request files, carry input, convert coordinates or draw random numbers as the other crates do | [mugen-file-system](crates/mugen-file-system/), [mugen-input](crates/mugen-input/), [mugen-geometry](crates/mugen-geometry/), [mugen-random](crates/mugen-random/) |
| Run the whole game inside another engine | [retro-mugen-game](crates/retro-mugen-game/) |
| See how a host engine runs it | [retro-mugen-engine-host](crates/retro-mugen-engine-host/) |
| Start the program on each platform | [retro-mugen](crates/retro-mugen/), [retro-mugen-h133](crates/retro-mugen-h133/), [retro-mugen-vita](crates/retro-mugen-vita/) |
| Prepare a game for retro-mugen | [retro-mugen-packer](crates/retro-mugen-packer/) |
| Play a match online with rollback | [netplay](crates/netplay/), [netplay-transport](crates/netplay-transport/), [netplay-protocol](crates/netplay-protocol/) |
| Host the online service, or test it with a bot | [lobby-service](crates/lobby-service/), [retro-mugen-bot](crates/retro-mugen-bot/) |
| Generate the state controller and trigger pages of the [site](docs/README.md) | [generate-reference-docs](crates/generate-reference-docs/) |

## Open a pull request

Read [AGENTS.md](AGENTS.md) first. It has the rules for the code, and says which sources decide how
the engine should behave. Then:

1. **Make one change per pull request**, from a branch off `main`.
2. **Change the documentation with the code.** If players or people who edit games will see the
   change, update its page of the [site](docs/README.md). If you change how a crate is used, update
   its README. [Writing the documentation](docs/WRITING.md),
   [reference comments](docs/REFERENCE-COMMENTS.md) and
   [writing crate READMEs](docs/CRATE-READMES.md) say how.
3. **Refresh the licence notices** if you changed `Cargo.lock`: run
   `scripts/list-third-party-licences.sh`.
4. **Title it with [Conventional Commits](https://www.conventionalcommits.org/)**, such as
   `fix: keep the music playing between rounds`. The title goes into the changelog and decides the
   next version.
5. **Say what you tested** and what you didn't.

Leave the version and `CHANGELOG.md` alone: a release changes them.

## Use a crate in your own project

You can use a part of retro-mugen without the rest. Your program reads the files, draws the pictures
and plays the sounds. [Explore the code](#explore-the-code) shows which crate does what.

For example, to import a character's artwork into another engine, such as Godot, start with
`mugen-sprites`: it gives each picture as RGBA pixels, and your code makes a texture from them. To run
the whole game there, start with `retro-mugen-game`.

The crates aren't on crates.io, so depend on them by Git. Add a `tag` with the
[release](https://github.com/jefersondaniel/retro-mugen/releases) you tested, and commit your
`Cargo.lock`. The Rust API can change between releases.

```toml
[dependencies]
mugen-sprites = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## Releases

[release-please](https://github.com/googleapis/release-please) keeps a pull request open with the
next version and its changelog, taken from the titles of the merged pull requests. Merging it
publishes a release. The [Publish release](.github/workflows/publish-release.yml) workflow then
compiles the programs for every platform, attests them and attaches them to the release. A platform
that fails doesn't hold back the others, and the macOS files can come later. To add the files a
release lacks, choose **Re-run failed jobs** in its run.
