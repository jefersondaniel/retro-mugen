---
title: What it plays
description: Which M.U.G.E.N games retro-mugen can run, where you can play them and which features are available.
---

retro-mugen runs games made for M.U.G.E.N 1.1. You can play against the computer or another player.

You can [try the demo](../play/) in your browser, or [run a game you already
have](../guides/run-your-game/).

## Your own game

retro-mugen comes without M.U.G.E.N game files. To play your own game, you need its game folder.
Look for the folder that contains `data/mugen.cfg`.

Games made on Windows usually need some preparation. retro-mugen treats uppercase and lowercase
letters in file paths as different. For example, `Hero.def` and `hero.def` are different filenames.

The **packer** prepares a copy of your game and fixes differences in capitalisation where it can.
Your original game stays unchanged.

[Run your M.U.G.E.N game](../guides/run-your-game/) explains how to prepare the game, build
retro-mugen and start playing.

## Where it runs

| Platform | Online play | Play logs |
|---|---|---|
| Desktop | Yes | Yes, with `--play-logs` |
| Web browser | Yes | No |
| Android | Android 7.0 and later | No |
| Libretro, including RetroArch | No | No |

The Android entry refers to the native Android build. There is no standalone Android app to install
yet. You can play on Android through RetroArch, using the libretro version.

See [how to run the game on each platform](../guides/run-your-game/#2-run-it).

## Screens, modes and fights

retro-mugen supports every screen in a M.U.G.E.N 1.1 screenpack. A **screenpack**, also called a
**motif**, defines the appearance of the game's menus and other screens.

You can play all the modes available from the title menu.

- **Arcade** includes the continue screen and character endings.
- **Versus** lets two players fight each other.
- **Team Arcade**, **Team Versus** and **Team Co-op** support Single, Simul and Turns teams.
- **Survival**, **Training** and **Watch** are also available.
- **Online** lets you fight another player over the internet on supported platforms.

Fights include character moves, hits, helpers, projectiles and effects. The engine also draws the
stage, its backgrounds and the fight screen.

You can save your game options, volume levels and controls on every platform. Gamepads can rumble on
platforms that support it.

## Online play

Both players need the same game files and the same version of retro-mugen.

Each player's device runs the entire fight. The two devices exchange only the players' button
inputs.

Online matches currently support two players, with one fighter on each side. Spectators are not
supported.

The [online play guide](../guides/online-play/) explains how to play a match and how to enable
online play for your own game.

## How close it is to M.U.G.E.N 1.1

Some parts of M.U.G.E.N 1.1 work differently in retro-mugen.

Use the [reference](../reference/) to check a particular setting, state controller or trigger. Each
entry explains what the engine supports fully, what it supports in part and what has no effect.

The reference also identifies differences from M.U.G.E.N 1.1.

## Building the engine

retro-mugen runs on [retro-game-engine](https://jefersondaniel.com/retro-game-engine/). The build
downloads it from crates.io as [`rge-engine`](https://crates.io/crates/rge-engine).

You can build retro-mugen from a regular `git clone` of the repository.
