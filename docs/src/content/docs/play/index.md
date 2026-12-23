---
title: Run your M.U.G.E.N game
description: Build retro-mugen, prepare a M.U.G.E.N game you already have with the packer, and play it on desktop, in the browser or in RetroArch.
---

This guide shows how to play a M.U.G.E.N 1.1 game you already have. There is no ready-made download
of retro-mugen yet: you build it from its source code, on your computer, with the commands below.

You will build retro-mugen, make a **packed** copy of your game that it can read, and start that
copy. The steps start the game on desktop. You can also play [in a browser](#play-in-a-browser) or
[in RetroArch](#play-in-retroarch).

To see the engine first without installing anything, [try the demo](../demo/).

## What you need

- **Your game**, as a folder or as a `.zip`, `.7z` or `.rar` archive.
- **retro-mugen's source code.** Download the source archive from the
  [repository](https://github.com/jefersondaniel/retro-mugen) and extract it. If you use git, you
  can clone the repository instead.
- **Rust**, which builds the program. Install it with [rustup](https://rustup.rs).
- **An internet connection** for the first build, which downloads the libraries retro-mugen uses.
- **On Linux, the ALSA and udev development packages**, to play on desktop. On Debian and Ubuntu
  they are `libasound2-dev` and `libudev-dev`.

You will use three folders.

| Folder | How to recognise it |
|---|---|
| retro-mugen's source | It contains `Cargo.toml` and the `crates` folder. Open a terminal here, and run every command below from here. |
| Your original game | It contains `data/mugen.cfg`, and usually the `chars` and `stages` folders. You can also start from the game's archive. |
| Your packed game | The packer creates it. This is the copy you play. |

This guide uses `~/games/MyGame` for the original game and `~/games/MyGame-packed` for the packed
one. Replace both paths with yours. Put quotation marks around a path that contains spaces.

## 1. Pack the game

The **packer** makes a copy of your game and corrects differences between uppercase and lowercase
letters in file names where it can. For example, retro-mugen doesn't find `Hero.def` when the file
is called `hero.def`, although M.U.G.E.N finds it on Windows. Your original game stays unchanged.

1. Install the packer. You do this only once.

   ```sh
   cargo install --path crates/retro-mugen-packer --locked
   ```

2. Pack the game. Give the packer your game's folder or archive, then the folder for the packed
   copy. Choose a new or empty folder outside the original game's folder.

   ```sh
   retro-mugen-packer import ~/games/MyGame ~/games/MyGame-packed
   ```

   On Windows, the command looks like this:

   ```powershell
   retro-mugen-packer import "C:\Games\My Game.zip" "C:\Games\My Game-packed"
   ```

3. Read what the packer prints when it finishes.

   - **A summary:** the packed game is ready. If the summary counts conflicts or missing files, you
     can still run the game. This is common, because many games name music they don't include. If
     something is missing when you play, see [If the packer reports a
     problem](#if-the-packer-reports-a-problem).
   - **An error message only:** the packer couldn't read the game or write the packed copy. Correct
     the problem and try again.

[Game packer](../reference/tools/packer/) explains the summary, and every command and option.

## 2. Run it

Build retro-mugen and start the packed game:

```sh
cargo run -p retro-mugen --features native --release -- --content ~/games/MyGame-packed
```

The first build takes the longest. `--release` builds the fast version of the program, which fights
need. `--content` tells it where the game is. Without `--content`, the program looks in the folder
you started it from.

See [Starting the engine](../reference/tools/starting-the-engine/) for the other options.

## 3. Check that the game works

Play the packed game once. The packer checks only the paths retro-mugen reads, so a short test finds
the rest.

1. Open the title screen and the character select screen. Check that every character and stage you
   expect is there.
2. Play a fight. Check the sprites, the sounds and the music.
3. Finish Arcade mode with one character to see an ending.

See [Controls](controls/) for the buttons. You can change the difficulty, volume and controls in
**Options**, and save them with **Options File → Save**. See [Game options](options/).

## Play in a browser

You can play in a browser on your own computer, or publish the game on a web site. [Pack the
game](#1-pack-the-game) first. These commands are for a Linux or macOS terminal, and they need
Python 3.

1. Install the web target for Rust:

   ```sh
   rustup target add wasm32-unknown-unknown
   ```

2. Install the `wasm-bindgen` tool in the version that retro-mugen uses. To find the version, open
   `Cargo.lock`, look for `name = "wasm-bindgen"` and read the next line. Write that number in place
   of `X.Y.Z`:

   ```sh
   cargo install wasm-bindgen-cli --version X.Y.Z --locked
   ```

3. Build the page:

   ```sh
   crates/retro-mugen/web/build.sh
   ```

4. Link the packed game into the page's folder, with the name `content`:

   ```sh
   ln -s ~/games/MyGame-packed crates/retro-mugen/web/content
   ```

5. Start a local web server:

   ```sh
   python3 crates/retro-mugen/web/serve.py --port 3000
   ```

6. Open `http://localhost:3000/` in your browser.

The browser must support Web Workers. Without them, you can open the menus, but no fight starts and
the browser's console says why.

**To put the game on a web site**, copy the `crates/retro-mugen/web` folder, including all of `pkg`,
and put the packed game in its `content` folder. The web server must:

- answer HTTP `Range` requests, as nginx, Apache and Caddy do;
- send `.sff` and `.snd` files without compressing them.

## Play in RetroArch

RetroArch and other libretro frontends load retro-mugen as a **core**, which is a library that runs
inside the frontend. The frontend must use an OpenGL or OpenGL ES video driver. In RetroArch, that
driver is `gl`. Online play isn't available there.

[Pack the game](#1-pack-the-game) first. These commands are for Linux.

1. Build the core:

   ```sh
   cargo build -p retro-mugen --release --features libretro --lib
   ```

2. Create an empty file named `retro-mugen.rge` in the packed game's folder. The frontend opens this
   file, and the core reads the game from the folder that contains it.

   ```sh
   touch ~/games/MyGame-packed/retro-mugen.rge
   ```

3. Start the game:

   ```sh
   retroarch -L target/release/libretro_mugen.so ~/games/MyGame-packed/retro-mugen.rge
   ```

RetroArch from Flatpak and RetroArch for Android need a few more settings. The
[README](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/README.md#libretro)
lists them.

## Play on Android

There is no Android app to install yet, and no ready-made core to download. If you build the core
for your device, you can play through RetroArch for Android.

If you are a developer, the
[README](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/README.md#android)
explains how to build the program's library for Android. No tool puts that library and a game into
an app yet.

## If the packer reports a problem

Open `retro-mugen-packer-report.txt` in the packed folder. For each path the packer changed or
couldn't resolve, the report gives the file and the line that contains it. Start with these two
results:

| Result | What it means | What to do |
|---|---|---|
| **conflict** | The packer can't make the path match its file. This happens, for example, when one folder contains both `A.sff` and `a.sff`. | Rename the file or edit the line in `MyGame`, then pack the game again. |
| **missing** | No file with that name is where the game looks, with any capitalisation. If the file is in another folder, the report says where. | Usually nothing: games often name files they don't include, such as a stage's music. If the game should have the file, add it to `MyGame` and pack the game again. |

If your game came with a `mugen.log` file, look for the missing file there. A file listed there was
already missing in M.U.G.E.N.

To pack the game again, choose a new folder, such as `~/games/MyGame-packed-2`, and run the game
from there.

[The report](../reference/tools/packer/#the-report) explains all the results.

## If files are missing in the game

If retro-mugen can't find a file, it usually continues without it and writes a **warning**. The
warning names every place where it looked. In this example, the logo storyboard has no sound file:

```text
[WARN retro_mugen::events] the sound file of data/logo.def is missing, so it is left out; looked for data/logo.snd, logo.snd
```

Warnings never appear on the game's screen. Look for them here:

| Platform | Where to find warnings |
|---|---|
| Desktop | The terminal you started the game from. |
| Web | The browser's developer console. In most browsers, press F12. |
| RetroArch | RetroArch's log. Turn on **Settings > Logging > Logging Verbosity** first. |
| Android | The system log, for developers: `adb logcat -s engine`. |

Some files are essential, such as `select.def` and the screenpack's `system.def`. If one of them is
missing, the game stops and writes the error in the same place. RetroArch also shows the error on
the screen.

<a id="after-editing-a-packed-game"></a>

## If you change the packed game

To add a character or edit a file, change the packed copy, then [update
it](../reference/tools/packer/#update-a-packed-game) with one command.

## Next

- [Play online](online/): play against someone over the internet with your own game.
- [Edit a game](../edit/): see how a game's files fit together, then make a first change.
- [Supported games and platforms](compatibility/): the modes and platforms retro-mugen supports.

**Source:** [missing-file
warnings](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/mugen-file-system/src/missing_file.rs#L43-L62),
[where the program logs
them](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen/src/events.rs#L99-L100)
