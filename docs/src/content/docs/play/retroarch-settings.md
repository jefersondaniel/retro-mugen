---
title: RetroArch settings and problems
description: Make the retro-mugen core faster or sharper in RetroArch, correct a fight that fills only the top of a phone, and find out why a game doesn't start.
---

Change how the retro-mugen core works in RetroArch, or find out why a game doesn't start. To install the
core and open a game, follow [Play in RetroArch](../retroarch/).

## If the game doesn't start

To see the core's messages, turn on **Settings → Logging → Logging Verbosity**.

| What you see | What to check |
|---|---|
| RetroArch can't load the core | The core is for another kind of device, or 64-bit in a 32-bit RetroArch. [Download the other one](../retroarch/#1-download-the-core). |
| `content must be a .rge marker` | You opened a file with another extension. Open the `.rge` file. |
| The core starts, but the game's files are missing | The `.rge` file must be in the packed game's folder, beside `data`. |
| `drawing on the CPU`, and the game is slow | Set the video driver to `gl`. |
| Nothing is drawn | Set the core option **Renderer** to **CPU**. |
| The game is slow on a small device | Set **Output quality** to **Fast**. If it is still slow, choose a smaller **Output size**. |
| The buttons do nothing | Check the controls of port 1 in **Settings → Input**. |

[If something goes wrong](../problems/#read-the-messages) explains warnings about the
game's own files.

## If the game fills only the top of the screen

On an upright Android phone, the fight can appear at the top with black space below it. Set the core to use
landscape orientation.

1. Start the game.
2. Open **Settings → Video → Output → Screen Orientation** and choose **90 deg**.
3. Choose **Quick Menu → Overrides → Save Core Overrides**. RetroArch saves the setting in
   `RetroArch/config/retro-mugen/retro-mugen.cfg`.
4. Close the game and load it again.

On a TV or tablet whose normal orientation is landscape, leave the setting at **Normal**. This
advice comes from RetroArch's source and hasn't been tested on those devices.

After you close the game, RetroArch's menu stays in portrait until you restart RetroArch or load the
game again.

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

## Can I use another extension?

No. The core opens only files that end in `.rge`. With any other extension, RetroArch shows this
message and the game doesn't start:

```text
retro-game-engine: content must be a .rge marker
```

retro-game-engine sets this extension, and it has no option to change it. Changing the extension in
RetroArch or in a [core information file](#show-the-cores-name-in-retroarch) doesn't help, because
the core still refuses the file.

## Use the core on a computer

There is no core to download for Windows, macOS or Linux computers, where retro-mugen's [own
program](../) does more: it also has online play. To use RetroArch there anyway, [build the
core](https://github.com/jefersondaniel/retro-mugen/blob/main/CONTRIBUTING.md#libretro).

**Source:** [the libretro part of retro-game-engine](https://github.com/jefersondaniel/retro-game-engine/blob/acad71781c12ce0087774de9eba640c6beae6517/crates/engine-libretro/src/core.rs#L353-L415)
