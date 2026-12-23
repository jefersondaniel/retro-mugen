---
title: Run your M.U.G.E.N game
description: Build retro-mugen, prepare a M.U.G.E.N game you already have with the packer, and play it on desktop, in the browser or in RetroArch.
---

You can play a M.U.G.E.N 1.1 game you already have. There is no ready-made download of retro-mugen
yet, so you build it on your computer, with commands in a terminal.

First, you make a **packed copy** of your game. Then you build retro-mugen and start that copy. Your
original game stays unchanged.

The steps below are for desktop. You can also play [in a browser](#play-in-a-browser) or [in
RetroArch](#play-in-retroarch). To try a fight without installing anything, [open the
demo](../demo/).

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
| retro-mugen's source | It contains `Cargo.toml` and the `crates` folder. |
| Your original game | It contains `data/mugen.cfg`, and usually the `chars` and `stages` folders. You can also start from the game's archive. |
| Your packed game | The packer creates it. This is the copy you play. |

This guide uses `~/games/MyGame` for the original game and `~/games/MyGame-packed` for the packed
one. Replace both paths with yours. If a path contains spaces, put it in quotation marks. On Linux
and macOS, start it with `$HOME` instead of `~`, as in `"$HOME/games/My Game-packed"`. On Windows,
write it like `"C:\Games\My Game-packed"`.

**Open a terminal in the folder of retro-mugen's source**, and run every command below from there.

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

   - **A summary:** the packer made the copy, and you can try it now. The summary may count
     conflicts or missing files. This is common, because many games name music they don't include.
     If something is missing when you play, see [If the packer reports a
     problem](#if-the-packer-reports-a-problem).
   - **An error message only:** the packer couldn't read the game or write the packed copy. Correct
     the problem and try again.

[Game packer](../reference/tools/packer/) explains the summary, and every command and option.

## 2. Run it

Build retro-mugen and start the packed game:

```sh
cargo run -p retro-mugen --features native --release -- --content ~/games/MyGame-packed
```

On Windows, with the paths of the example above:

```powershell
cargo run -p retro-mugen --features native --release -- --content "C:\Games\My Game-packed"
```

The first build takes the longest. `--release` builds the fast version of the program, which fights
need. `--content` tells it where the game is. Without `--content`, the program looks in the folder
you started it from.

See [Starting the engine](../reference/tools/starting-the-engine/) for the other options.

## 3. Check that the game works

The packer checks only the paths of files, so try the packed game before you rely on it.

1. Open the character select screen. Check that the characters you expect are there.
2. Choose a mode that lets you choose the stage, such as Training, and look through the stages.
3. Play a fight. Check the pictures, the sounds and the music.
4. To see an ending, finish Arcade mode with a character that has one.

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

### If a fight doesn't start in the browser

The browser must support Web Workers. While a fight loads, the workers work out what each
character's moves can do for the computer players. Without them, the menus open, but the fight
doesn't start. The browser's console says why.

If you publish the game, copy the whole `crates/retro-mugen/web` folder and put the packed game in
its `content` folder. Include everything in `pkg/`, especially `pkg/snippets/`. The workers load
files from there too. If your site uses a content security policy, make sure it allows module
workers.

### Serve the game files

Use a server that answers HTTP `Range` requests. These let the browser ask for part of a file. The
character select screen reads portraits from the select cache when it can. Otherwise, it requests
just the parts of the sprite files that contain the portraits. When a fight loads, the browser
requests each fighter's whole sprite file in one request.

- The included `serve.py` answers `Range` requests and returns `304 Not Modified` when the browser
  already has an up-to-date copy.
- `python3 -m http.server` ignores `Range`. Without a select cache, the first portrait of each
  character then costs a download of the whole sprite file.
- nginx, Apache, Caddy and many static web hosts support `Range` by default.
- Turn off compression on the fly for `.sff` and `.snd` files. The browser needs to request byte
  ranges from the original files.

File paths are case-sensitive. You don't need retro-game-engine's `asset-index.txt`, because
retro-mugen never asks the server to list a folder.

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

### Give RetroArch access to the game in Flatpak

If you installed RetroArch through Flatpak, give it access to both the packed game and the folder
where you built the core. From the root of retro-mugen's source, run

```sh
flatpak run --filesystem="$HOME/games/MyGame-packed" --filesystem="$PWD" org.libretro.RetroArch
```

### Set up RetroArch for Android

These steps were checked in RetroArch 1.22.2. The core can't change either setting for you.

**If you can't see `retro-mugen.rge`**, turn on **Load Content → File Browser → Filter by current
core**. RetroArch remembers this setting. After you load the game once, you can also open it from
your history.

**If the fight appears at the top of an upright phone with black space below it**, set the core to
use landscape orientation.

1. Start the game.
2. Open **Settings → Video → Output → Screen Orientation** and choose **90 deg**.
3. Choose **Quick Menu → Overrides → Save Core Overrides**. RetroArch saves the setting in
   `RetroArch/config/retro-mugen/retro-mugen.cfg`.
4. Close the game and load it again.

On a TV or tablet whose normal orientation is landscape, leave the setting at **Normal**. This
advice comes from RetroArch's source and hasn't been tested on those devices.

After you close the game, RetroArch's menu stays in portrait until you restart RetroArch or load the
game again.

## Play on Android

There is no Android app to install yet, and no ready-made core to download. If you build the core
for your device, you can play through RetroArch for Android.

To build the native Android library, open **Build for the web, libretro or Android** in the
`README.md` of your copy of retro-mugen's source. The build produces a library. You need to package
the library and the game files yourself to make an Android app.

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

If you play in another language, also look for **absent in one language**. The missing file may
belong to the language you use. [The report](../reference/tools/packer/#the-report) explains every
result.

To pack the game again, choose a new folder, such as `~/games/MyGame-packed-2`. Then use the command
in [Run it](#2-run-it) with the new folder after `--content`.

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
