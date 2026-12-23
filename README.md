<p align="center">
  <a href="https://jefersondaniel.com/retro-mugen/">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/src/assets/brand/readme-logo-dark.png">
      <img src="docs/src/assets/brand/readme-logo-light.png" alt="RetroMugen" width="480">
    </picture>
  </a>
</p>

<p align="center">
  retro-mugen is a Rust engine for fighting games made with M.U.G.E.N&nbsp;1.1.
</p>

<h3 align="center">
  <a href="https://jefersondaniel.com/retro-mugen/demo/">Play the demo in your browser</a>
</h3>

<p align="center">
  <a href="https://github.com/jefersondaniel/retro-mugen/releases/latest">Download</a> ·
  <a href="https://jefersondaniel.com/retro-mugen/play/">Run your game</a> ·
  <a href="https://jefersondaniel.com/retro-mugen/edit/">Edit</a> ·
  <a href="https://jefersondaniel.com/retro-mugen/reference/">Reference</a> ·
  <a href="#build-from-source">Build</a> ·
  <a href="#explore-the-code">Use the crates</a>
</p>

---

- **Play solo** in Arcade or Survival. The computer learns each fighter's moves from the
  character files and learns your habits as you fight.
- **Play together** on one device. Face a friend in Versus or join forces in Team Co-op.
- **[Play online](https://jefersondaniel.com/retro-mugen/play/online/)** with a friend
  using a room code, or choose Quick match to find another player.

## Play and edit your game

retro-mugen ships no M.U.G.E.N content. You can use a game folder containing `data/mugen.cfg`
or a `.zip`, `.7z` or `.rar` archive. The packer makes a copy and leaves your original game
unchanged.

**[Download the latest release](https://github.com/jefersondaniel/retro-mugen/releases/latest)**
for Linux, Windows, macOS or Android, or as a RetroArch core for Android and ARM handhelds, then
**[run your game](https://jefersondaniel.com/retro-mugen/play/)**. You can also play in a browser. [Check compatibility](https://jefersondaniel.com/retro-mugen/play/compatibility/)
to see what each platform supports and where retro-mugen differs from M.U.G.E.N 1.1.
You can also [change the controls](https://jefersondaniel.com/retro-mugen/play/controls/)
for your keyboard or gamepad.

**[Edit a game](https://jefersondaniel.com/retro-mugen/edit/)** to learn how its files fit
together. Start by [adding a character](https://jefersondaniel.com/retro-mugen/edit/add-a-character/)
or [making a stage from one picture](https://jefersondaniel.com/retro-mugen/edit/make-a-stage/).

**[Open the reference](https://jefersondaniel.com/retro-mugen/reference/)** to look up a
file, setting, state controller or trigger.

## Build from source

Install [Rust](https://rustup.rs/) and open a terminal in the repository's root.
A regular clone is enough. Cargo downloads the host engine, retro-game-engine, from
crates.io as [`rge-engine`](https://crates.io/crates/rge-engine).

### Desktop

The desktop version runs on Linux, Windows and macOS. On Linux, install the ALSA and udev
development packages first.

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
[play guide](https://jefersondaniel.com/retro-mugen/play/) also gives the Windows commands.

<details>
<summary><strong>Build for the web, libretro, Android or Allwinner H133</strong></summary>

### Web

Install the `wasm32-unknown-unknown` target. Look up the version of `wasm-bindgen` in
`Cargo.lock` and install the same version of `wasm-bindgen-cli`.

This script builds the web version.

```sh
crates/retro-mugen/web/build.sh
```

[Run the web build](https://jefersondaniel.com/retro-mugen/play/#play-in-a-browser)
with the included server, which supports HTTP `Range` requests. The browser needs
Web Workers to start a fight.

### Libretro

Build the core for a frontend with an OpenGL or OpenGL ES video driver.

```sh
cargo build -p retro-mugen \
  --release --features libretro \
  --lib
```

[Load the core in RetroArch](https://jefersondaniel.com/retro-mugen/play/retroarch/)
or another libretro frontend.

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
  --version 0.12.0 --locked
```

### Allwinner H133

The [retro-mugen-h133](crates/retro-mugen-h133/) crate is the program for devices with this chip,
which have no graphics processor. The
[Compile programs](.github/workflows/compile-programs.yml) workflow contains its build.

</details>

## Test

Run `cargo fmt` to format the code and `cargo test --workspace` to run the tests.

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

## Releases

[release-please](https://github.com/googleapis/release-please) keeps a pull request open with the
next version and its changelog, taken from the titles of the merged pull requests. Merging it
publishes a release. The [Publish release](.github/workflows/publish-release.yml) workflow then
compiles the programs for every platform, attests them and attaches them to the release. A platform
that fails doesn't hold back the others, and the macOS files can come later. To add the files a
release lacks, choose **Re-run failed jobs** in its run.

## Explore the code

Read [AGENTS.md](AGENTS.md) before making a change. [Cargo.toml](Cargo.toml) defines
the workspace. Its crates live in [crates/](crates/), and each has a README with an example.
[Writing crate READMEs](docs/CRATE-READMES.md) says how to write one.

You can use a part of retro-mugen in your own project. The `mugen-*` crates read and run game
data without the host engine. Your program reads the files, draws the pictures and plays the sounds.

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
| Start the program on each platform | [retro-mugen](crates/retro-mugen/), [retro-mugen-h133](crates/retro-mugen-h133/) |
| Prepare a game for retro-mugen | [retro-mugen-packer](crates/retro-mugen-packer/) |
| Play a match online with rollback | [netplay](crates/netplay/), [netplay-transport](crates/netplay-transport/), [netplay-protocol](crates/netplay-protocol/) |
| Host the online service, or test it with a bot | [lobby-service](crates/lobby-service/), [retro-mugen-bot](crates/retro-mugen-bot/) |
| Generate the state controller and trigger pages of the [site](docs/README.md) | [generate-reference-docs](crates/generate-reference-docs/) |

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

## Licence

retro-mugen uses the [MIT licence](LICENSE). The
[bundled fonts](crates/retro-mugen-engine-host/fonts/) keep their own licences.

Parts of the game logic follow Ikemen-GO. [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)
contains its licence and those of the Rust crates the programs use. After changing
`Cargo.lock`, run `scripts/list-third-party-licences.sh` to refresh the Rust crate notices.

M.U.G.E.N is a trademark of Elecbyte. retro-mugen is an independent project.
