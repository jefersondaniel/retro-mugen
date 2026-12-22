---
title: Characters and formats
description: A character's files, how retro-mugen reads them, and the sprite, sound and palette formats.
sidebar:
  order: 0
---

A character is a folder with a `.def` file. The `.def` names the character's other files, and
`select.def` names the `.def`. This section covers each of those files, and the sprite, sound and
palette formats a character uses. Stages, screenpacks and the fight screen read sprites and
animations with the same readers.

## A character's files

| File | What it holds | Page |
|---|---|---|
| `.def` | Its name, its files, its palettes and its arcade storyboards | [The `.def` file](def-file/) |
| `.cns` | Its constants: life, size, speeds, gravity, win quotes | [Constants](constants/) |
| `.cns`, `.st` | Its states and their controllers | [State files](state-files/) |
| `.air` | Its actions: the sprites each one shows, and its collision boxes | [Animations (`.air`)](animations-air/) |
| `.cmd` | Its commands, and usually its state -1 | [Commands (`.cmd`)](commands-cmd/) |
| `.sff` | Its sprites | [Sprites (SFF)](sff/) |
| `.act` | Its selectable palettes | [Palettes (ACT)](palettes-act/) |
| `.snd` | Its sounds | [Sounds and music](snd-and-music/) |

Characters made for WinMUGEN or M.U.G.E.N 1.0, and characters made at other sizes, have a page of
their own: [Older characters and `localcoord`](older-characters/).

The controllers a state file uses are listed under [State controllers](../state-controllers/), and
the triggers its expressions read under [Triggers](../triggers/). The language of those
expressions is under [Expressions](../expressions/).

## What stops a character from loading

A character that can't load leaves its cell on the select screen without a fighter, or stops the
fight that needs it. These stop it:

- its `.def` names no `sprite` or no `anim` file;
- a file it names can't be found, other than its sound file or a palette;
- its `.def` names no `cns` file, or no state file (`st`, `st0`, `st1`…);
- its `.air` file has no action, or its sprite file holds none of the sprites its actions show.

A missing sound file is not an error: the character plays without sounds. A missing palette file
is not one either: see [Palettes](palettes-act/).

## What only warns

Most mistakes inside a file cost the character one thing, not the whole character:

- a controller with an unreadable trigger or parameter is left out of its state;
- an unreadable `[Statedef]` parameter counts as not written;
- a box list in the `.air` file whose count doesn't match its lines is read as far as it goes.

The engine writes a warning for each of them. The warning names the `.def`, the section and the
reason, for example:

```text
chars/kfm/kfm.def: left out of its states: [State 200, 1]: tme = 3: invalid trigger: tme (at byte 3)
```

Where a warning shows depends on the host:

| Host | Where warnings go |
|---|---|
| Desktop | The terminal retro-mugen was started from (standard error) |
| Web | The browser's developer console |
| Android | `adb logcat`, under the tag `engine` |
| Libretro | The frontend's log |

A command that can't be read is left out without a warning: its name is never true by it.

:::note[Differs from M.U.G.E.N 1.1]
M.U.G.E.N 1.1 stops on a syntax error in a state file. retro-mugen loads the character without
the controller it can't read, and warns.
:::

## Paths

Paths written in a character's files use `/` or `\`, and are relative to the `.def`. The engine
looks for each file in the character's folder first, then at the root of the content folder, then
in `data/`. The `cns` file, the state files and `stcommon` are also looked for in the
screenpack's folder, before `data/`.

Paths are case-sensitive on every host. A path written `KFM.sff` doesn't find `kfm.sff`. Games
made on Windows often have such paths: prepare them with the packer's `import`, which repairs the
case of every path (see [Run your M.U.G.E.N game](../../guides/run-your-game/#1-pack-the-game)).

## Text files

`.def`, `.cns`, `.st`, `.cmd` and `.air` files share one text format:

- `[Section]` names and keys match without regard to case.
- `;` starts a comment that runs to the end of the line.
- When a key is written twice in a section, the first one counts.
- Numbers are read leniently: `10abc` reads as 10. A key written with nothing after `=` keeps its
  default.
- Text that isn't UTF-8, such as Shift-JIS names, shows as replacement characters (`�`).
- A language section such as `[ja.Info]` replaces the whole plain section when
  `[Config] Language` in `mugen.cfg` names that language. Keys the language section leaves out are
  not read from the plain one. `[Statedef]`, `[State]` and `[Command]` sections have no language
  versions.

**Source:** [`mugen-text/src/text_file.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/mugen-text/src/text_file.rs#L1-L140),
[`mugen-file-system/src/path.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/mugen-file-system/src/path.rs#L38-L111),
[`retro-mugen-game/src/loading/character_loader.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen-game/src/loading/character_loader.rs#L405-L583)
