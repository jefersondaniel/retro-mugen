# retro-mugen-vita

`retro-mugen-vita` plays a M.U.G.E.N game on a PlayStation Vita or a PlayStation TV.
Use it to build the app you install on the console.

You supply the game: the app reads it from a folder on the memory card. It is an experiment. It has run in a corrected build of the [Vita3K](https://vita3k.org) emulator, and never on a console.

No release of retro-mugen has the app yet. Until one does, build it with the steps below.

## Run from the checkout

You build the app on an x86-64 Linux computer, from the root of the repository. You need Rust from [rustup](https://rustup.rs/), Python 3.11 or newer, `zip`, `unzip`, and the source of [retro-game-engine](https://github.com/jefersondaniel/retro-game-engine), which has the scripts that make the package. Take the release that [Cargo.toml](Cargo.toml) has of `rge-vita`:

```sh
version="$(sed -n 's/^rge-vita = "=\(.*\)"$/\1/p' crates/retro-mugen-vita/Cargo.toml)"
git clone --branch "v$version" https://github.com/jefersondaniel/retro-game-engine ~/retro-game-engine
```

Install [VitaSDK](https://vitasdk.org), and the nightly Rust that the engine's script names:

```sh
~/retro-game-engine/scripts/vita/install_sdk.sh ~/vitasdk
rustup toolchain install --component rust-src \
  "$(grep -om 1 'nightly-[0-9-]*' ~/retro-game-engine/scripts/vita/build.sh)"
```

## First example

**1. Build the app.**

```sh
VITASDK=~/vitasdk scripts/package-vita-app.sh ~/retro-game-engine retro-mugen-vita.vpk
```

The last line it prints names the file it made.

**2. Start it without a game.** You need an emulator, Vita3K. This app was tried only in a corrected version of it, which you build yourself: the engine's guide, [PlayStation Vita](https://jefersondaniel.com/retro-game-engine/advanced/playstation-vita/), links to it. Vita3K's own release 0.2.1 skips two of the processor's instructions, so some calculations come out wrong there. Set up either one as [Vita3K's quickstart](https://vita3k.org/quickstart.html) says, but leave out its firmware and font packages, which this app doesn't need. Install the file with **File > Install Archive**, then start **retro-mugen**. The app has no game to open yet, so it must say:

```text
The game could not start.
The folder with its files is missing: ux0:data/retro-mugen
```

To install the same file on a console, follow the steps under *On a console* in the engine's guide, with this file in place of the demo's.

**3. Play a game.** Pack your game with [retro-mugen-packer](../retro-mugen-packer/). Copy what is in the packed folder to `ux0:data/retro-mugen`, so that `data/` is directly inside. In Vita3K on Linux, that is the folder `~/.local/share/Vita3K/Vita3K/ux0/data/retro-mugen`, unless you chose another place for its files. Start **retro-mugen** again: it opens with the game's logo or title screen. When you leave with **Exit**, the app ends normally, and then Vita3K itself crashes.

## Using it in a host

The code here is one call, `engine_vita::run_from::<retro_mugen::RetroMugen>("ux0:data/retro-mugen")`. `RetroMugen` is the game from [retro-mugen](../retro-mugen/), and `engine_vita` is the library of [`rge-vita`](https://crates.io/crates/rge-vita), retro-game-engine's host for this console. That crate is in beta: its API can still change. To run your own retro-game-engine game on it, follow [the engine's guide](https://jefersondaniel.com/retro-game-engine/advanced/playstation-vita/).

This crate is a workspace of its own, because Cargo reads a release profile only from the top of a workspace, and this one optimises the whole program as one unit for the console's slow processor. It has no lock file in the repository: the script starts from the game's, and `rge-vita` has an exact version, so both use the same versions.

## Limits

- Online play has been tried in the emulator only, against a desktop computer in the same network. Nobody has tried it on a console or over the Internet. It needs a game whose `mugen.cfg` names a service.
- There is no rumble, and only one player has controls.
- The program has 160 MiB for what it allocates: the game's files, decoded pictures and sounds, and everything else. The images on the graphics chip have memory of their own. The game plans what it keeps from those 160 MiB, and a program that still runs out closes without a message.
- `title-id` in [Cargo.toml](Cargo.toml) must never change: the console would take the next version for another app.

## Further reading

- See the whole program, and its build in GitHub Actions. [src/main.rs](src/main.rs) · [`vita` job](../../.github/workflows/compile-programs.yml)
- Look up the buttons. Cross is South and Circle is East. [Controls](https://jefersondaniel.com/retro-mugen/play/controls/)
- Build for another platform, or find another part of the engine. [Build from source](../../CONTRIBUTING.md#build-from-source) · [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
