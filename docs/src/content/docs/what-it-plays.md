---
title: What it plays
description: What retro-mugen plays of M.U.G.E.N 1.1, where it runs, and where to go next.
---

retro-mugen plays games made for M.U.G.E.N 1.1, on desktop, the web, Android and libretro.

## Screens, modes and fights

- **Screens:** every screen of a 1.1 motif.
- **Modes:** every mode of the title menu, online play included:
  - arcade, with endings and the continue screen
  - versus
  - team arcade, team versus and team co-op, with Single, Simul and Turns teams
  - survival, training and watch
- **Opponents:** the computer or a second player.
- **Fights:** moves, hits, helpers, projectiles and effects, on stages with their backgrounds and
  the fight screen.
- **Options:** game options, volumes and controls, saved on every host.
- **Rumble:** pads rumble where the host supports it.

It runs on [retro-game-engine](https://jefersondaniel.com/retro-game-engine/), fetched from crates.io as
[`rge-engine`](https://crates.io/crates/rge-engine). A plain `git clone` builds.

## Where it runs

| | Desktop | Web | Android | Libretro |
|---|---|---|---|---|
| Online play | Yes | Yes | 7.0 and later | No |
| Play logs | With `--play-logs` | No | No | No |

How to run each is in [Run your M.U.G.E.N game](../guides/run-your-game/#2-run-it).

## Online play

Two players each run the whole fight on their own machine, and only their buttons travel between
them. Both need the same game files and the same version of retro-mugen. For now it is two
players, single fighters, with no spectators. How it works, and how to turn it on for your game:
[Online play](../guides/online-play/).

## Your own game

retro-mugen ships no M.U.G.E.N content: point it at a game folder, the one that holds
`data/mugen.cfg`. Games made on Windows usually need one step first, with the packer, because
paths are case-sensitive here. [Run your M.U.G.E.N game](../guides/run-your-game/) walks through
it.

## How close it is to M.U.G.E.N 1.1

The [reference](../reference/) has a page for every state controller, trigger and key: each says
whether it works fully, in part or not at all, and where retro-mugen does something different from
M.U.G.E.N 1.1.
