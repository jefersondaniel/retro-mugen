---
title: Play in RetroArch
description: What RetroArch is, how to add retro-mugen to it as a core, and how to open a M.U.G.E.N game with an .rge file.
---

You can play your M.U.G.E.N game inside RetroArch, on a computer, an Android phone or a small Linux
handheld. You download retro-mugen as a RetroArch **core**, add an empty `.rge` file to your game, and
open that file in RetroArch.

## What RetroArch is

[RetroArch](https://www.retroarch.com) is a free program that runs games and emulators. It has one
menu for all of them, and you set up your gamepad and screen only once. RetroArch can't run a game
alone. Each kind of game needs its own core.

| Word | What it means |
|---|---|
| Core | A library that runs one kind of game. retro-mugen is the core for M.U.G.E.N games. |
| Content | The file you open with a core. For retro-mugen, it is the `.rge` file in your game's folder. |
| Frontend | A program that loads cores. RetroArch is the best-known one. |
| Libretro | The name of the system that connects cores and frontends. |

Some things work differently from the desktop version:

- [Online play](../online/) isn't available.
- RetroArch's save states and rewind don't work with this core.
- The core doesn't read your keyboard. RetroArch turns your keyboard or gamepad into its own
  gamepad, the RetroPad. [Controls](../controls/) lists what each RetroPad button does.

## What you need

- **RetroArch**, installed on the device where you will play.
- **Your packed game.** [Pack the game](../#1-pack-the-game) explains how to make it. This guide
  uses `~/games/MyGame-packed`.
- **The retro-mugen core** for that device, from the [latest
  release](https://github.com/jefersondaniel/retro-mugen/releases/latest). RetroArch's own list of
  downloads doesn't include retro-mugen.

## 1. Download the core

Open the [latest release](https://github.com/jefersondaniel/retro-mugen/releases/latest), download the
file for the device that runs RetroArch, and extract it. `X.Y.Z` stands for the version.

| Device | File |
|---|---|
| Linux PC, 64-bit Intel or AMD | `retro-mugen-vX.Y.Z-retroarch-linux-x86_64.zip` |
| Windows PC, 64-bit Intel or AMD | `retro-mugen-vX.Y.Z-retroarch-windows-x86_64.zip` |
| Mac, Apple silicon or Intel | `retro-mugen-vX.Y.Z-retroarch-macos-universal.zip` |
| Android, 64-bit | `retro-mugen-vX.Y.Z-retroarch-android-arm64.zip` |
| Android, 32-bit | `retro-mugen-vX.Y.Z-retroarch-android-armv7.zip` |
| Linux handheld, 64-bit ARM | `retro-mugen-vX.Y.Z-retroarch-linux-arm64.zip` |
| Linux handheld, 32-bit ARM | `retro-mugen-vX.Y.Z-retroarch-linux-armv7.zip` |

The core is the file `retro_mugen_libretro.so`. It ends in `.dll` on Windows and in `.dylib` on
macOS, and it is `retro_mugen_libretro_android.so` on Android.

A core works only on the kind of device it was built for. For example, the core for a Linux PC
doesn't load on a phone. On Android, choose the 32-bit or 64-bit file to match **RetroArch**, not the
phone.

On macOS, remove the mark that blocks downloaded files. Run this in a terminal, in the extracted
folder:

```sh
xattr -dr com.apple.quarantine .
```

### Build the core instead

To build the core for your own computer, follow [Build it yourself](../#build-it-yourself) up to the
fourth step. Then run:

```sh
cargo build -p retro-mugen --release --features libretro --lib
```

The core is in the `target/release` folder: `libretro_mugen.so` on Linux, `libretro_mugen.dylib` on
macOS and `retro_mugen.dll` on Windows. Rename it to the name above.

## 2. Add the .rge file to your game

RetroArch opens a file, not a folder. Create an empty file that ends in `.rge` in your packed game's
folder, beside `data` and `chars`. The core loads the game from the folder that contains this file.

On Linux and macOS:

```sh
touch ~/games/MyGame-packed/MyGame.rge
```

On Windows, in PowerShell:

```powershell
New-Item "C:\Games\MyGame-packed\MyGame.rge"
```

Choose any name before `.rge`. RetroArch shows it in **History**, so use your game's name.

### Can I use another extension?

No. The core opens only files that end in `.rge`. With any other extension, RetroArch shows this
message and the game doesn't start:

```text
retro-game-engine: content must be a .rge marker
```

retro-game-engine sets this extension, and it has no option to change it. Changing the extension in
RetroArch or in a [core information file](#show-the-cores-name-in-retroarch) doesn't help, because
the core still refuses the file.

## 3. Open the game

### From RetroArch's menu

You install the core only once.

1. Copy the core to RetroArch's downloads folder. **Settings → Directory** shows where RetroArch
   keeps its folders.
2. Choose **Load Core → Install or Restore a Core**, then the core's file.
3. Choose **Load Core** again, then the core. It appears with its file name, such as
   `retro_mugen_libretro.so`.
4. Choose **Load Content**, open your packed game's folder, and choose the `.rge` file.

If you don't see the `.rge` file, turn on **Load Content → File Browser → Filter by Current Core**.

After the first time, open the game from **History**. Don't use **Start Core**: it starts the core
without your game.

### From a terminal

You can also start the game with one command, without installing the core. Run it in the folder with
the extracted core.

On Linux:

```sh
retroarch -L ./retro_mugen_libretro.so ~/games/MyGame-packed/MyGame.rge
```

On macOS, with RetroArch in the Applications folder:

```sh
/Applications/RetroArch.app/Contents/MacOS/RetroArch \
  -L ./retro_mugen_libretro.dylib ~/games/MyGame-packed/MyGame.rge
```

On Windows, in PowerShell, with the folder where you installed RetroArch:

```powershell
& "C:\RetroArch-Win64\retroarch.exe" -L .\retro_mugen_libretro.dll "C:\Games\MyGame-packed\MyGame.rge"
```

### With RetroArch from Flatpak

RetroArch from Flatpak can't see all your folders. Give it access to the packed game and to the
folder with the extracted core:

```sh
flatpak run --filesystem="$HOME/games/MyGame-packed" --filesystem="$PWD" \
  org.libretro.RetroArch \
  -L "$PWD/retro_mugen_libretro.so" "$HOME/games/MyGame-packed/MyGame.rge"
```

## Show the core's name in RetroArch

This step is optional. A small text file, the **core information file**, tells RetroArch the core's
name and the files it opens. RetroArch then shows the name instead of `retro_mugen_libretro.so`, and
you can go straight to **Load Content** without choosing the core first.

1. Check that RetroArch's cores folder contains the core with its original name, such as
   `retro_mugen_libretro.so`. **Settings → Directory** shows where the folder is.
2. Copy `retro_mugen_libretro.info` from the download to RetroArch's core information folder.
3. Restart RetroArch.

The two files must have the same name before the dot. You can open the `.info` file in a text editor
and change `display_name`, but keep its other two lines. On Android, you can't add this file, because
RetroArch keeps the folder private, so the download doesn't include it.

## Change how the core draws

Open **Quick Menu → Core Options** while the game runs.

| Option | What it does | Default |
|---|---|---|
| Renderer | Chooses what draws the game. **Auto** uses OpenGL if RetroArch offers it, and the processor if not. The processor can be much slower. | Auto |
| Output size | Sets how many pixels the core draws. A smaller number is faster but less sharp. **Auto** draws no more pixels than the screen shows, when the core can find the screen's size. | Auto |
| Output quality | Chooses how the picture is made smaller: **Fast**, **Smooth** or **Sharp**. It has an effect only when the picture is smaller than the game's own size. | Smooth |

Renderer and Output size change when you next load the game. Output quality changes at once.

For the fastest drawing, set RetroArch's video driver to `gl`, in **Settings → Drivers → Video**.
The core can't use Vulkan or Direct3D.

## Set up RetroArch for Android

Install the core from RetroArch's menu, as in [Open the game](#from-retroarchs-menu).

These steps were checked in RetroArch 1.22.2. The core can't change either setting for you.

**If you can't see the `.rge` file**, turn on **Load Content → File Browser → Filter by Current
Core**. RetroArch remembers this setting.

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

## Play on a Linux handheld

Many small handhelds run Linux and start their games with RetroArch. The two ARM cores were tested on
one handheld each:

| Core | Tested on | Needs |
|---|---|---|
| `linux-arm64` | An R36S clone with a Rockchip RK3326 and ArkOS, RetroArch 1.19.1 | glibc 2.30 or newer |
| `linux-armv7` | A handheld with a Rockchip RK3126 and its maker's RetroArch 1.7.4 | glibc 2.29 or newer, and a processor with NEON |

Other handhelds may work too. Copy the core to the cores folder of the handheld's RetroArch, and your
packed game, with its `.rge` file, to the memory card. ArkOS keeps its 64-bit cores in
`/home/ark/.config/retroarch/cores`.

If the handheld starts games from its own menu instead of RetroArch's, add the core to that menu. How
to do it depends on the handheld's system.

Devices with an Allwinner H133 chip have no RetroArch. They have [their own
program](../#play-on-a-device-with-an-allwinner-h133).

## If the game doesn't start

To see the core's messages, turn on **Settings → Logging → Logging Verbosity**.

| What you see | What to check |
|---|---|
| RetroArch can't load the core | The core was built for another system or processor. Download the core for the device that runs RetroArch. |
| `content must be a .rge marker` | You opened a file with another extension. Open the `.rge` file. |
| The core starts, but the game's files are missing | The `.rge` file must be in the packed game's folder, beside `data`. With Flatpak, RetroArch must have access to that folder. |
| `drawing on the CPU`, and the game is slow | Set the video driver to `gl`. |
| Nothing is drawn | Set the core option **Renderer** to **CPU**. |
| The game is slow on a small device | Set **Output quality** to **Fast**. If it is still slow, choose a smaller **Output size**. |
| The buttons do nothing | Check the controls of port 1 in **Settings → Input**. |

[If files are missing in the game](../#if-files-are-missing-in-the-game) explains warnings about the
game's own files.

**Source:** [the libretro part of retro-game-engine](https://github.com/jefersondaniel/retro-game-engine/blob/acad71781c12ce0087774de9eba640c6beae6517/crates/engine-libretro/src/core.rs#L353-L415)
