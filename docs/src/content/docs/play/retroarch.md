---
title: Play in RetroArch
description: What RetroArch is, how to add retro-mugen to it as a core, and how to open a M.U.G.E.N game with an .rge file.
---

You can play your M.U.G.E.N game inside RetroArch, on a computer or an Android phone. You build
retro-mugen as a RetroArch **core**, add an empty `.rge` file to your game, and open that file in
RetroArch.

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
- **retro-mugen's source code and Rust**, to build the core. See [What you need](../#what-you-need).
  RetroArch's own list of downloads doesn't include retro-mugen.

## 1. Build the core

In the folder of retro-mugen's source, run:

```sh
cargo build -p retro-mugen --release --features libretro --lib
```

The core is in the `target/release` folder. Its name depends on your system.

| System | Core |
|---|---|
| Linux | `libretro_mugen.so` |
| macOS | `libretro_mugen.dylib` |
| Windows | `retro_mugen.dll` |

A core works only on the kind of device it was built for. For example, a core built on a Linux PC
doesn't load on a phone. For small Linux consoles, see [Building for ARM
handhelds](https://jefersondaniel.com/retro-game-engine/advanced/libretro/#building-for-arm-handhelds)
in the documentation of retro-game-engine, the library retro-mugen runs on.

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
   `libretro_mugen.so`.
4. Choose **Load Content**, open your packed game's folder, and choose the `.rge` file.

If you don't see the `.rge` file, turn on **Load Content → File Browser → Filter by Current Core**.

After the first time, open the game from **History**. Don't use **Start Core**: it starts the core
without your game.

### From a terminal

You can also start the game with one command, without installing the core. Run it in the folder of
retro-mugen's source.

On Linux:

```sh
retroarch -L target/release/libretro_mugen.so ~/games/MyGame-packed/MyGame.rge
```

On macOS, with RetroArch in the Applications folder:

```sh
/Applications/RetroArch.app/Contents/MacOS/RetroArch \
  -L target/release/libretro_mugen.dylib ~/games/MyGame-packed/MyGame.rge
```

On Windows, in PowerShell, with the folder where you installed RetroArch:

```powershell
& "C:\RetroArch-Win64\retroarch.exe" -L target\release\retro_mugen.dll "C:\Games\MyGame-packed\MyGame.rge"
```

### With RetroArch from Flatpak

RetroArch from Flatpak can't see all your folders. Give it access to the packed game and to the
folder of retro-mugen's source:

```sh
flatpak run --filesystem="$HOME/games/MyGame-packed" --filesystem="$PWD" \
  org.libretro.RetroArch \
  -L "$PWD/target/release/libretro_mugen.so" "$HOME/games/MyGame-packed/MyGame.rge"
```

## Show the core's name in RetroArch

This step is optional. A small text file, the **core information file**, tells RetroArch the core's
name and the files it opens. RetroArch then shows the name instead of `libretro_mugen.so`, and you
can go straight to **Load Content** without choosing the core first.

1. In RetroArch's cores folder, rename the core to `retro_mugen_libretro.so`. Use `.dylib` on macOS
   and `.dll` on Windows.
2. In RetroArch's core information folder, create a text file called `retro_mugen_libretro.info`
   with these lines:

   ```ini
   display_name = "M.U.G.E.N (retro-mugen)"
   corename = "retro-mugen"
   supported_extensions = "rge"
   ```

3. Restart RetroArch.

The two files must have the same name before the dot. You can change `display_name`, but keep the
other two lines. On Android, you can't add this file, because RetroArch keeps the folder private.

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

The core must be built for Android and for your phone's processor. There is no ready-made one to
download.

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

## If the game doesn't start

To see the core's messages, turn on **Settings → Logging → Logging Verbosity**.

| What you see | What to check |
|---|---|
| RetroArch can't load the core | The core was built for another system or processor. Build it for the device that runs RetroArch. |
| `content must be a .rge marker` | You opened a file with another extension. Open the `.rge` file. |
| The core starts, but the game's files are missing | The `.rge` file must be in the packed game's folder, beside `data`. With Flatpak, RetroArch must have access to that folder. |
| `drawing on the CPU`, and the game is slow | Set the video driver to `gl`. |
| Nothing is drawn | Set the core option **Renderer** to **CPU**. |
| The game is slow on a small device | Set **Output quality** to **Fast**. If it is still slow, choose a smaller **Output size**. |
| The buttons do nothing | Check the controls of port 1 in **Settings → Input**. |

[If files are missing in the game](../#if-files-are-missing-in-the-game) explains warnings about the
game's own files.

**Source:** [the libretro part of retro-game-engine](https://github.com/jefersondaniel/retro-game-engine/blob/acad71781c12ce0087774de9eba640c6beae6517/crates/engine-libretro/src/core.rs#L353-L415)
