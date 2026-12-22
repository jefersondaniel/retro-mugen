---
title: Engine
description: Settings, command line and files the engine itself reads.
sidebar:
  order: 0
  label: Overview
---

These pages cover what the engine reads before any character or screen: the game's own settings
file, how the program is started, the names of keys and pad buttons, and the files the engine
writes for you. Characters, screens, stages and fights have reference sections of their own.

| Page | What it covers |
|---|---|
| [`mugen.cfg`](mugen-cfg/) | Every section and key of `data/mugen.cfg` the engine reads, its default and its range, and the stock keys it doesn't read. |
| [Command line and environment](command-line-and-environment/) | Command-line flags, environment variables, the web page's query parameters and the build's Cargo features. |
| [Input names](input-names/) | The key and pad names `[P1 Keys]` and `[P1 Joystick]` take, the default layouts, the fixed keys and rumble. |
| [File syntax](file-syntax/) | The text format every `.def` and `.cfg` file shares: sections, keys, comments, quotes, numbers and case. |
| [retro-mugen-packer](packer/) | The tool that turns a M.U.G.E.N game into a folder retro-mugen can play. |
| [Saved settings](saved-settings/) | What Options → Save keeps, where, and how it is read back. |
| [Play logs](play-logs/) | The match records a desktop build can keep, and what they hold. |
| [Computer players](computer-players/) | What you can set about the computer opponents. |

## How to read these pages

Each item carries two badges. The first says where it comes from:

- **1.1**: M.U.G.E.N 1.1 has it.
- **Ikemen-GO**: an extra of Ikemen-GO, an open-source engine that runs M.U.G.E.N content, which
  retro-mugen accepts too.
- **retro-mugen**: retro-mugen's own.

The second says how far it is supported: **Full**, **Partial** (the page says what is missing) or
**Ignored** (read, but it changes nothing). Keys the engine doesn't read at all are listed under
**Not read** at the end of their page.

Where retro-mugen behaves differently from the M.U.G.E.N 1.1 documentation, a **Differs from
M.U.G.E.N 1.1** note says what retro-mugen does.

Some behaviour belongs to retro-game-engine, the library retro-mugen runs on: where the content
folder is on each host, and where saved data is kept. Those pages link to
[its documentation](https://jefersondaniel.com/retro-game-engine/).
