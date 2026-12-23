---
title: Run your M.U.G.E.N game
description: Download retro-mugen, prepare a M.U.G.E.N game you already have with the packer, and play it on desktop, in the browser or in RetroArch.
---

You can play a M.U.G.E.N 1.1 game you already have, on Linux, Windows or macOS. You download
retro-mugen, make a **packed copy** of your game, and start that copy with a command in a terminal.
Your original game stays unchanged.

The steps below are for desktop. You can also play [in RetroArch](retroarch/), [in a
browser](#play-in-a-browser) or [on other devices](#play-on-android). To try a fight without
installing anything, [open the demo](../demo/).

## What you need

- **Your game**, as a folder or as a `.zip`, `.7z` or `.rar` archive.
- **retro-mugen**, from its [latest release](https://github.com/jefersondaniel/retro-mugen/releases/latest).

You will use three folders.

| Folder | How to recognise it |
|---|---|
| retro-mugen | You extract it from the download. It contains the programs `retro-mugen` and `retro-mugen-packer`, and on macOS also `retro-mugen.app`. |
| Your original game | It contains `data/mugen.cfg`, and usually the `chars` and `stages` folders. You can also start from the game's archive. |
| Your packed game | The packer creates it. This is the copy you play. |

This guide uses `~/games/MyGame` for the original game and `~/games/MyGame-packed` for the packed
one. Replace both paths with yours. If a path contains spaces, put it in quotation marks. On Linux
and macOS, start it with `$HOME` instead of `~`, as in `"$HOME/games/My Game-packed"`. On Windows,
write it like `"C:\Games\My Game-packed"`.

## Download retro-mugen

1. Open the [latest release](https://github.com/jefersondaniel/retro-mugen/releases/latest) and
   download the file for your computer. `X.Y.Z` stands for the version.

   | Computer | File |
   |---|---|
   | Linux, 64-bit Intel or AMD | `retro-mugen-vX.Y.Z-linux-x86_64.tar.gz` |
   | Windows, 64-bit Intel or AMD | `retro-mugen-vX.Y.Z-windows-x86_64.zip` |
   | macOS, Apple silicon or Intel | `retro-mugen-vX.Y.Z-macos-universal.tar.gz` |

2. Extract the file.
3. **Open a terminal in the extracted folder**, and run every command below from there.
4. On macOS, allow the programs to run. They aren't signed by an Apple developer, so macOS blocks
   them after a download. You do this once for each download.

   ```sh
   xattr -dr com.apple.quarantine .
   ```

Windows may also show a warning, because the programs aren't signed. Choose **More info → Run
anyway**.

The Linux programs need glibc 2.35 or newer, which Ubuntu 22.04 and Debian 12 have. For another kind
of computer, [build retro-mugen yourself](#build-it-yourself). To make sure that a file comes from
this project, see [Check a download](#check-a-download).

## 1. Pack the game

The **packer** makes a copy of your game and corrects differences between uppercase and lowercase
letters in file names where it can. For example, retro-mugen doesn't find `Hero.def` when the file
is called `hero.def`, although M.U.G.E.N finds it on Windows. Your original game stays unchanged.

1. Pack the game. Give the packer your game's folder or archive, then the folder for the packed
   copy. Choose a new or empty folder outside the original game's folder.

   ```sh
   ./retro-mugen-packer import ~/games/MyGame ~/games/MyGame-packed
   ```

   On Windows, the command looks like this:

   ```powershell
   .\retro-mugen-packer.exe import "C:\Games\My Game.zip" "C:\Games\My Game-packed"
   ```

2. Read what the packer prints when it finishes.

   - **A summary:** the packer made the copy, and you can try it now. The summary may count
     conflicts or missing files. This is common, because many games name music they don't include.
     If something is missing when you play, see [If the packer reports a
     problem](#if-the-packer-reports-a-problem).
   - **An error message only:** the packer couldn't read the game or write the packed copy. Correct
     the problem and try again.

[Game packer](../reference/tools/packer/) explains the summary, and every command and option.

## 2. Run it

Start the packed game:

```sh
./retro-mugen --content ~/games/MyGame-packed
```

On Windows, with the paths of the example above:

```powershell
.\retro-mugen.exe --content "C:\Games\My Game-packed"
```

`--content` tells the program where the game is. Without `--content`, the program looks in the folder
you started it from.

See [Starting the engine](../reference/tools/starting-the-engine/) for the other options.

### Start it with a double-click

On Windows and macOS, you can also start the game without a terminal:

1. On macOS, first allow the programs to run, as in [Download retro-mugen](#download-retro-mugen).
   Otherwise the app may not find the game.
2. Copy the program with the fighter's icon into the packed game's folder, beside `data` and `chars`.
   It is `retro-mugen.exe` on Windows and `retro-mugen.app` on macOS.
3. Double-click it.

The program plays the game in the folder it is in. If its window closes at once, start it from a
terminal instead, which shows the reason.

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
game](#1-pack-the-game) first.

There is no download for this. You build the page from [retro-mugen's source code, with
Rust](#build-it-yourself). These commands are for a Linux or macOS terminal in the folder of the
source, and they need Python 3.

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

RetroArch is a program that runs games and emulators from one menu. You can add retro-mugen to it as
a **core** and play your packed game there, without online play. [Play in RetroArch](retroarch/)
explains what RetroArch is, how to add the core and how to open your game.

## Play on Android

The [latest release](https://github.com/jefersondaniel/retro-mugen/releases/latest) has an Android
app, `retro-mugen-vX.Y.Z-android-demo.apk`. It contains the [demo's](../demo/) game, so you can try a
fight. It needs Android 5.1 or newer and a **gamepad**, because the app has no buttons on the screen.
Android asks you to allow the installation, because the app doesn't come from a store.

The app can't open another game. To play your own game, use [RetroArch for
Android](retroarch/#set-up-retroarch-for-android), or make an app that contains it.

To make an app, you need the source code, the Android SDK and NDK, and a JDK. The script
`scripts/package-android-app.sh` takes a packed game and writes an APK. Its first lines list what to
install. Run it in the folder of the [source](#build-it-yourself):

```sh
scripts/package-android-app.sh ~/games/MyGame-packed MyGame.apk \
  --app-id com.example.mygame --label "My Game"
```

Choose a different `--app-id` for each game. Android treats two apps with the same id as one, so the
second would replace the first.

## Play on a device with an Allwinner H133

Some HDMI game sticks and handhelds, such as the SJGAM M22 Pro, have an Allwinner H133 chip. They run
Linux, but they don't have RetroArch. The [latest
release](https://github.com/jefersondaniel/retro-mugen/releases/latest) has a program for them,
`retro-mugen-vX.Y.Z-h133.tar.gz`.

Copy the program and your packed game to the device's memory card. Then have the device's menu run
the program with the game's folder. How to add a program to the menu depends on the device.

```sh
./retro-mugen-h133 /path/to/MyGame-packed
```

The program takes the whole screen. To quit, hold **Select** and **Start** for a second. It has no
online play.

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

## Build it yourself

Build retro-mugen from its source code to play in a browser, to play on a computer that has no
download, or to change the program.

1. Install Rust with [rustup](https://rustup.rs).
2. On Linux, install the ALSA and udev development packages. On Debian and Ubuntu they are
   `libasound2-dev` and `libudev-dev`.
3. Download the source archive from the [repository](https://github.com/jefersondaniel/retro-mugen)
   and extract it, or clone the repository with git.
4. Open a terminal in the folder of the source. It contains `Cargo.toml` and the `crates` folder.
5. Build the program and the packer. The first build needs an internet connection, to download the
   libraries retro-mugen uses.

   ```sh
   cargo build --release --locked -p retro-mugen --features native
   cargo build --release --locked -p retro-mugen-packer
   ```

The programs are in the `target/release` folder. Use them from there, as in the steps above.

## Check a download

Every file of a release has an **attestation**: a signed record that GitHub built the file from this
repository. To check a file, install the [GitHub command line tool](https://cli.github.com) and run
this command with the file's name:

```sh
gh attestation verify retro-mugen-vX.Y.Z-linux-x86_64.tar.gz --repo jefersondaniel/retro-mugen
```

The release also has `SHA256SUMS.txt`, with the checksum of every file.

## Next

- [Play online](online/): play against someone over the internet with your own game.
- [Edit a game](../edit/): see how a game's files fit together, then make a first change.
- [Supported games and platforms](compatibility/): the modes and platforms retro-mugen supports.

**Source:** [missing-file
warnings](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/mugen-file-system/src/missing_file.rs#L43-L62),
[where the program logs
them](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen/src/events.rs#L99-L100)
