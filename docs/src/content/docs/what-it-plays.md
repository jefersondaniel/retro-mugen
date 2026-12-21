---
title: What it plays
description: What retro-mugen plays of M.U.G.E.N 1.1, where it runs, and what a game folder needs.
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

How to run each is in the [README](https://github.com/jefersondaniel/retro-mugen#run).

## Online play

Two players each run the whole fight on their own machine, and only their buttons travel between
them. A small service introduces the two players; once their games are connected, it is out of the
way.

- Both players need the same game files and the same version of retro-mugen. Joining a room with
  different ones is refused, naming what differs; Quick match only pairs players who match.
- The players connect directly when their networks allow it. Each can see the other's public
  address, and the game says so before the first match.
- Some pairs of networks cannot reach each other directly. They need a relay, which the service
  hands out when it has one; without one, the game gives up after 30 seconds.
- Not yet: more than two players, team modes other than single fighters, spectators and
  reconnection.

A game folder names its service in `data/mugen.cfg`, unless the host names one: the
`RETRO_MUGEN_ONLINE_SERVICE` environment variable on desktop, or the page's `online` parameter on
the web. With neither, the title offers no online play:

```ini
[Online]
Service = wss://online.example.org
```

## M.U.G.E.N content

retro-mugen ships no M.U.G.E.N content. Point it at a content folder: the folder that holds
`data/mugen.cfg`, such as a M.U.G.E.N 1.1 installation.

Paths in content files are case-sensitive.

## Preparing a game

Games made on Windows often write a path in a different case than the file's name. retro-mugen
won't find those files. Prepare the game first, from its folder or its `.zip`, `.7z` or `.rar`
archive:

```sh
cargo run -p retro-mugen-packer --release -- import <game> <output>
```

This writes a new folder, `<output>`, with:

- the game's data files, every path matching its file exactly;
- a select cache, so the select and versus screens load faster;
- a report of what changed and what is still missing.

The original game is never changed. Run retro-mugen with `--content <output>`. More in
[`crates/retro-mugen-packer`](https://github.com/jefersondaniel/retro-mugen/tree/main/crates/retro-mugen-packer).
