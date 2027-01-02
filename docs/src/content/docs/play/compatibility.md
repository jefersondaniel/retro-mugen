---
title: Supported games and platforms
description: Which M.U.G.E.N games retro-mugen can run, where you can play them and which features are available.
---

retro-mugen runs games made for M.U.G.E.N 1.1. You can play against the computer or another player,
on desktop, in a browser, or in RetroArch.

retro-mugen comes without M.U.G.E.N game files. You can [try the demo](../../demo/) in your browser,
or [run a game you already have](../).

## Your own game

You need the game's folder, the one that contains `data/mugen.cfg`.

On Windows and macOS, you can usually play the game as it is. Everywhere else, `Hero.def` and `hero.def`
are different files, and games made on Windows often mix them. The **packer** makes a copy of your game and
corrects these differences where it can. [Pack a game](../pack/) shows how to use it.

The PlayStation Vita may treat the two as the same file, but nobody has tried it, so pack the game for it too.

## Where it runs

| Platform | Online play | Play logs |
|---|---|---|
| Desktop (Linux, Windows, macOS) | Yes | Yes, with `--play-logs` |
| Web browser | Yes | No |
| Android | Android 7.0 and later | No |
| Libretro, including RetroArch | No | No |
| Devices with an Allwinner H133 | No | No |
| PlayStation Vita (experimental) | Yes, tried in the emulator only | No |

The PlayStation Vita version has been tried only in an emulator. [Play on a PlayStation Vita](../vita/) says
what works there.

The Android row refers to the Android app. The one you can download contains the demo's game. To play
your own game on Android, use RetroArch. There is no version for iPhone or iPad.

Every platform except the browser has a [ready-made download](../#download). The RetroArch downloads are for
Android and ARM Linux handhelds.

[Play logs](../../host/play-logs/) are records of your matches that help tune the computer players.

[Download and play](../) has a guide for each platform. To put your game on a web page or in an Android app,
see [Publish a game](../../host/publish-a-game/).

## Screens, modes and fights

retro-mugen supports every screen in a M.U.G.E.N 1.1 screenpack. A **screenpack**, also called a
**motif**, defines the appearance of the game's menus and other screens.

You can play all the modes available from the title menu, if the platform has the players they need.

- **Arcade** includes the continue screen and character endings.
- **Versus** lets two players fight each other.
- **Team Arcade** and **Team Versus** let you choose Single, Simul or Turns teams.
- **Team Co-op** and **Survival Co-op** let two people fight together as a Simul team. Player 1
  chooses how the computer's team fights.
- **Survival**, **Training** and **Watch** are also available.
- **Online** lets you fight another player over the internet on supported platforms.

The PlayStation Vita version has one player. **Versus**, **Team Versus**, **Team Co-op** and **Survival Co-op** can
still be on its title menu, but you can't get past choosing the characters, as the second player has no controls.
Circle goes back.

Fights include character moves, hits, helpers, projectiles and effects. The engine also draws the
stage, its backgrounds and the fight screen.

You can save your game options, volume levels and controls on every platform. Gamepads can rumble on
platforms that support it.

## Online play

Both players need the same game files and the same version of retro-mugen. Online matches currently
support two players, with one fighter on each side. Spectators are not supported.

[Play online](../online/) explains how to play a match and how to enable online play for your own
game.

## How close it is to M.U.G.E.N 1.1

Some parts of M.U.G.E.N 1.1 work differently in retro-mugen.

Use the [reference](../../reference/) to check a particular setting, state controller or trigger.
Each entry explains what the engine supports fully, what it supports in part and what has no effect.
It also identifies differences from M.U.G.E.N 1.1.

## The library behind retro-mugen

retro-mugen runs on a library called
[retro-game-engine](https://jefersondaniel.com/retro-game-engine/). The library decides where each
platform looks for the game folder and where it keeps [saved
data](../options/#where-settings-are-kept).

You can build retro-mugen from a regular `git clone` of the repository. The build downloads the
library from crates.io as [`rge-engine`](https://crates.io/crates/rge-engine).
