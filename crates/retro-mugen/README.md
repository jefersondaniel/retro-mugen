# retro-mugen

`retro-mugen` plays a M.U.G.E.N 1.1 game folder on a computer, in a browser, on Android or in a libretro frontend such as RetroArch.
Use it to run a game you have, or to see how a finished program puts the other crates together.

You supply the game: a folder that contains `data/mugen.cfg`, its characters and its stages. The program opens the window, reads the files, plays the sound and saves the player's options through [retro-game-engine](https://jefersondaniel.com/retro-game-engine/). To put the game inside another engine, start with [retro-mugen-game](../retro-mugen-game/) instead.

## Run from the checkout

Run the commands from the repository's root. You need Rust and a graphical desktop. On Linux, also install the ALSA and udev development packages (`libasound2-dev` and `libudev-dev` on Debian and Ubuntu).

Always choose a platform feature. On a computer it is `native`. Without one, the program compiles, then stops with an error that asks for `native`.

## First example

This example uses [godot-mugen-data](https://github.com/jefersondaniel/godot-mugen-data), the small game in the [browser demo](https://jefersondaniel.com/retro-mugen/demo/). Its character is licensed for noncommercial use. The first command downloads the game beside your checkout, and the second starts it.

```sh
git clone https://github.com/jefersondaniel/godot-mugen-data.git ../godot-mugen-data
cargo run -p retro-mugen --release --features native -- --content ../godot-mugen-data
```

A window opens on the title menu, which begins with **ARCADE** and **VS MODE**. Leave the menu alone and a fight between two computer players starts. To play, press Enter on **ARCADE** and choose the character with `,`. Press Esc on the title menu to quit.

To run your own game, pass its folder to `--content`. On Linux, a game made on Windows may lose characters or sounds, because file names must match in uppercase and lowercase. [Pack it first](../retro-mugen-packer/) to fix that.

## Using it in a host

The game is the same on every platform. Each one starts it differently and finds the game folder in its own way.

| Platform | Cargo feature | Where the game folder comes from | Files for it |
|---|---|---|---|
| Linux, Windows, macOS | `native` | `--content`, then the `RGE_CONTENT_DIR` variable, then the current folder | [src/main.rs](src/main.rs), and [build.rs](build.rs) for the Windows icon and stack size |
| macOS app | `native` | The folder that holds `retro-mugen.app`, when opened from the Finder | [macos/Info.plist](macos/Info.plist), packaged by [package-macos-app.sh](../../scripts/package-macos-app.sh) |
| Web | `netplay` | `web/content/`, named in the page | [web/](web/): `build.sh` writes `pkg/`, `index.html` is the page and `serve.py` is a local server |
| Android | `native` | Inside the app | `[package.metadata.rge]` in [Cargo.toml](Cargo.toml), packaged by [package-android-app.sh](../../scripts/package-android-app.sh) |
| Libretro | `libretro` | The folder of the `.rge` file the player opens | [libretro/](libretro/): the text file that gives RetroArch the core's name |

[Build from source](../../CONTRIBUTING.md#build-from-source) has the command for each one. The `native` feature includes `netplay`, which connects online play to the network.

The library exports one type, `RetroMugen`, which implements the engine's `Game` trait. Another program built on retro-game-engine can run it: [retro-mugen-h133](../retro-mugen-h133/) does so in one line for devices with no graphics processor, and [retro-mugen-vita](../retro-mugen-vita/) for the PlayStation Vita. Read [src/program.rs](src/program.rs) for what happens in each frame, and [src/events.rs](src/events.rs) for how each request from the game becomes a sound, an image or a saved setting.

Two more features help compare builds on a device. `measurement-window` logs the clock and the processor time at the start and end of 30 seconds of the first fight you start. `frame-stages` also records the engine's timing of each part of a frame.

## Limits

- The libretro core has no online play, because a frontend can pause or rewind the game.
- In a browser, fights need Web Workers. Without them, the menus open but no fight starts.
- A game must name an online service before the title menu offers online play. [Play online](https://jefersondaniel.com/retro-mugen/play/online/#if-online-is-missing)

## Further reading

- Look up the command-line flags, the online service setting and the build options. [Starting the engine](https://jefersondaniel.com/retro-mugen/reference/tools/starting-the-engine/)
- Prepare and play your own game on each platform. [Download and play](https://jefersondaniel.com/retro-mugen/play/) · [Controls](https://jefersondaniel.com/retro-mugen/play/controls/)
- Open the Rust API from the checkout with `cargo doc -p retro-mugen --lib --open`. [Public exports](src/lib.rs)
- See the adapters between the game and the engine, or find another part of the project. [retro-mugen-engine-host](../retro-mugen-engine-host/) · [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
