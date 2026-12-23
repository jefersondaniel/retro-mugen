---
title: Characters and file formats
description: Find the files that control a character's appearance, moves and sounds, and learn what to check when a character fails to load.
sidebar:
  label: Character files
  order: 0
---

To add a character to the selection screen, edit [`select.def`](../screens/select-def/). To change
the character itself, open its `.def` file.

For example, `kfm` in `select.def` refers to `chars/kfm/kfm.def`. That file lists Kung Fu Man's
sprites, animations, commands and other files. Find the one you need below.

## A character's files

| What you want to change | File | Reference |
|---|---|---|
| The character's name, files, palettes or arcade storyboards | `.def` | [Character .def file](def-file/) |
| Life, size, speed, gravity or win quotes | `.cns` | [Constants](constants/) |
| How the character behaves and which controllers run | `.cns`, `.st` | [State files](state-files/) |
| Which sprites appear in an animation and where its collision boxes are | `.air` | [Animations](animations-air/) |
| Button combinations and the moves they activate | `.cmd` | [Commands](commands-cmd/) |
| The character's sprites | `.sff` | [Sprites](sff/) |
| The colours players can choose | `.def`, `.act` or an SFF v2 `.sff` | [Palettes](palettes-act/) |
| The character's sounds | `.snd` | [Sounds and music](snd-and-music/) |

A single `.cns` file can contain both constants and states. The `.cmd` file usually also contains
state -1, which turns commands into moves.

Stages, screenpacks and the fight screen use the same sprite and animation formats. retro-mugen
reads those formats in the same way wherever they appear.

For characters made for WinMUGEN or M.U.G.E.N 1.0, or drawn at a different resolution, see [Older
characters and localcoord](older-characters/).

When editing states, you may also need these references.

- [State controllers](../state-controllers/) describe the actions a state can perform.
- [Triggers](../triggers/) describe the information a state can check.
- [Expressions](../expressions/) explain how to write conditions and calculations.

## What stops a character from loading

If a character fails to load, its cell on the character selection screen may be empty. The engine
may also stop a fight that needs that character.

Check the following items in the character's `.def` file.

1. **Sprites and animations.** The `[Files]` section must include both `sprite` and `anim`.
2. **Constants.** The section must include `cns`.
3. **States.** The section must list at least one state file, using `st`, `st0`, `st1` or another
   numbered `st` key.
4. **File paths.** Check that the engine can find the files that `[Files]` names. Sound and palette
   files are exceptions, as explained below. A missing arcade storyboard doesn't stop the character
   from loading.

Also check the contents of the animation and sprite files. The `.air` file must contain at least one
action. The sprite file must contain at least one of the sprites used by those actions.

A missing sound file allows the character to load and fight without sounds. A missing palette file
also allows the character to load. See [Palettes](palettes-act/) for how the engine chooses a
palette in that case.

<a id="what-only-warns"></a>

## When a character loads with warnings

Most errors inside a character's files affect only the part the engine cannot read.

| Problem | What happens |
|---|---|
| A controller has an unreadable trigger or parameter | The engine skips that controller. The rest of the state still loads. |
| A `[Statedef]` parameter cannot be read | The engine treats the parameter as missing. |
| A collision box list in an `.air` file contains a different number of lines from its declared count | The engine reads the boxes it can. |

The engine reports each of these problems in a warning. The warning identifies the character's
`.def` file, the section and the reason.

For example, this warning reports an unknown trigger called `tme`.

```text
chars/kfm/kfm.def: left out of its states: [State 200, 1]: tme = 3: invalid trigger: tme (at byte 3)
```

You can find warnings in the following places.

| Platform | Where to look |
|---|---|
| Desktop | The terminal you started retro-mugen from, on standard error |
| Web | The browser's developer console |
| Android | `adb logcat`, under the tag `engine` |
| Libretro | The frontend's log |

:::note[Differs from M.U.G.E.N 1.1]
M.U.G.E.N 1.1 stops when it encounters a syntax error in a state file. retro-mugen reports a warning
and loads the character without the controller it cannot read.
:::

### Commands that fail without a warning

The engine silently skips a command it cannot read. The skipped command cannot make a `Command`
trigger true.

Several commands can share a name. Another valid command with the same name can still activate the
trigger.

See [Commands](commands-cmd/) for the rules for writing a command.

## Paths

Write paths relative to the character's `.def` file. You can use either `/` or `\` to separate
folder names.

The engine searches for files in this order.

1. The character's folder.
2. The root of the game folder.
3. The screenpack's folder, for `cns`, state files and `stcommon` only.
4. The game's `data/` folder.

Paths are case-sensitive on every platform. For example, a path written as `KFM.sff` does not match
a file named `kfm.sff`.

Games made on Windows often contain paths like these. The packer's `import` command repairs
differences in capitalisation when preparing the game.

See [Pack the game](../../guides/run-your-game/#1-pack-the-game).

## Text files

The `.def`, `.cns`, `.st`, `.cmd` and `.air` files share a [common text
format](../engine/file-syntax/).

- Section names and keys ignore differences between uppercase and lowercase letters.
- A semicolon (`;`) starts a comment that continues to the end of the line.
- If an ordinary key appears twice in a section, the engine uses the first one. A state controller
  can have several trigger lines with the same number.
- The engine accepts a number followed by other characters. For example, it reads `10abc` as `10`.
- A key with nothing after `=` usually keeps its default. A blank file name means no file. See
  [Blank values](../engine/file-syntax/#blank-values).
- The engine reads text as UTF-8. Other encodings, such as Shift-JIS, can cause letters in names to
  appear as `�`.

### Language sections

The `Language` key in the `[Config]` section of [`mugen.cfg`](../engine/mugen-cfg/#config) selects
the game's language.

For example, if the language is `ja`, the engine uses `[ja.Info]` in place of `[Info]` when both are
present.

The language-specific section replaces the entire original section. If a key is missing from
`[ja.Info]`, the engine does not look for it in `[Info]`.

`[Statedef]`, `[State]` and `[Command]` sections do not support language-specific versions.

**Source:** [`mugen-text/src/text_file.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/mugen-text/src/text_file.rs#L1-L140),
[`mugen-file-system/src/path.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/mugen-file-system/src/path.rs#L38-L111),
[`retro-mugen-game/src/loading/character_loader.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen-game/src/loading/character_loader.rs#L405-L583)
