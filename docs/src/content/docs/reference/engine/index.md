---
title: Game settings and tools
description: Find out where to change a game's settings and controls, how to start or pack a game, and which files retro-mugen writes for you.
sidebar:
  label: Overview
  order: 0
---

Use these pages to change a game's settings and controls, to prepare a M.U.G.E.N game for
retro-mugen, or to choose how the program starts.

Most settings are in one file, [`mugen.cfg`](mugen-cfg/). It is in the `data` folder of your game.

## Find what you need

| What you want to do | Page |
|---|---|
| Change the game's size, difficulty, round time, volume or language | [mugen.cfg](mugen-cfg/) |
| Choose the keys and gamepad buttons | [Keyboard and gamepad names](input-names/) |
| Keep the options you changed in the game, or go back to `mugen.cfg` | [Saved settings](saved-settings/) |
| Make the computer easier or harder to beat | [Computer players](computer-players/) |
| Prepare a M.U.G.E.N game for retro-mugen | [Game packer](packer/) |
| Start a game from the command line, or name an online service | [Command line and environment variables](command-line-and-environment/) |
| Understand how to write a `.def` or `.cfg` file | [File syntax](file-syntax/) |
| Record matches to help tune the computer players | [Play logs](play-logs/) |

Characters, screens, stages and the fight screen have their own sections. [Find a file or
feature](../) lists them all.

The badges on these pages show where a key comes from and how much of it works. See [What the
support badges mean](../#what-the-support-badges-mean).

## The library behind retro-mugen

retro-mugen runs on a library called retro-game-engine. The library decides where each platform
looks for the game folder and where it keeps saved data. For those subjects, these pages link to
[its documentation](https://jefersondaniel.com/retro-game-engine/).
