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
  <a href="#build-from-source">Build</a>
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
the workspace. Its crates live in [crates/](crates/).

- **M.U.G.E.N data.** The `mugen-*` crates read and run game data without depending
  on the host engine. [mugen-ai](crates/mugen-ai/README.md) implements the computer players.
- **The game.** [retro-mugen-game](crates/retro-mugen-game/) runs the game.
  [retro-mugen-engine-host](crates/retro-mugen-engine-host/) connects it to the host engine.
  [retro-mugen](crates/retro-mugen/) starts the program on each platform.
- **Online play.** The [netplay crates](crates/netplay/README.md) connect the players.
  The [lobby service](crates/lobby-service/README.md) helps them find each other.
  The [test bot](crates/retro-mugen-bot/README.md) plays online without a window.
- **Documentation.** The [site](docs/README.md) lives in `docs/`. The
  [reference generator](crates/generate-reference-docs/) builds the state controller
  and trigger pages from comments in the code.

## Licence

retro-mugen uses the [MIT licence](LICENSE). The
[bundled fonts](crates/retro-mugen-engine-host/fonts/) keep their own licences.

Parts of the game logic follow Ikemen-GO. [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)
contains its licence and those of the Rust crates the programs use. After changing
`Cargo.lock`, run `scripts/list-third-party-licences.sh` to refresh the Rust crate notices.

M.U.G.E.N is a trademark of Elecbyte. retro-mugen is an independent project.
