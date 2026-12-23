# retro-mugen-packer

`retro-mugen-packer` turns a M.U.G.E.N game into a new folder that retro-mugen can play.
Use it to repair a game made on Windows, where a path may spell `Hero.def` for a file stored as `HERO.DEF`.

You supply the game as a folder or as a `.zip`, `.7z` or `.rar` archive. You get a copy of the files the game uses, with its paths corrected to match their files, and a report of anything left to fix. The game you supply is never changed. This is a command-line program with no Rust API. The copied files keep their M.U.G.E.N formats, so another program that reads those formats can load them too.

Details: [Commands](#commands) · [The report](#the-report) · [What import does](#what-import-does) · [What is never copied](#what-is-never-copied) · [Limits](#limits)

## Run from the checkout

You need [Rust](https://rustup.rs/) and a clone of this repository. Run this from the repository's root, with your game's path and a new or empty folder for the result:

```sh
cargo run --locked --release -p retro-mugen-packer -- import ~/games/MyGame ~/games/MyGame-packed
```

No option is needed. `import` prints a summary and writes the full report to `retro-mugen-packer-report.txt` in the new folder. Then give that folder to retro-mugen with `--content ~/games/MyGame-packed`.

## First example

retro-mugen treats uppercase and lowercase letters in paths as different on every platform, as Linux, Android and web servers do. M.U.G.E.N on Windows doesn't. A game that relies on this runs there, and loses characters, stages, sounds or music in retro-mugen.

This example makes a tiny game with that problem, beside your checkout. Its select list, the file that names the playable characters, asks for `Hero/Hero.def`. The file is stored as `Chars/hero/HERO.DEF`. The commands are for a Linux or macOS terminal, in the repository's root:

```sh
mkdir -p ../tiny-game/data ../tiny-game/Chars/hero
printf '[Options]\nmotif = data/system.def\n' > ../tiny-game/data/mugen.cfg
printf '[Files]\nselect = select.def\n' > ../tiny-game/data/system.def
printf '[Characters]\nHero/Hero.def\n' > ../tiny-game/data/select.def
printf '[Files]\n' > ../tiny-game/Chars/hero/HERO.DEF

cargo run --locked -p retro-mugen-packer -- check ../tiny-game
```

`check` plans the import and prints its report without writing anything:

```text
retro-mugen-packer report
input: ../tiny-game

game folder: .
references: 8 — 3 exact, 1 repaired, 0 conflicts, 0 missing, 0 naming no file, 4 optional and absent, 0 absent in one language
changes: 2 renamed, 1 lines rewritten
files: 4 copied (0 MB), 0 not copied, 0 entries skipped, 0 outside the game folder

== Renamed to lowercase (2)
  Chars -> chars
  Chars/hero/HERO.DEF -> chars/hero/hero.def

== Rewritten lines (1)
  data/select.def:2: Hero/Hero.def -> hero/hero.def

== Optional files absent (the engine does without them: its own fonts, the debug start stage, TrueType fonts expected from Windows) (4)
  (the engine): font `font/options.def`
  (the engine): font `font/f-6x9.def`
  (the engine): font `font/f-4x6.def`
  (the engine): stage `stages/stage0-720.def`
```

The `repaired` reference is the character. With 0 conflicts and 0 missing files, the exit status is 0: enter `echo $?` right after the command to see it. This game has no artwork, so it shows the repair but can't be played.

Now write the repaired copy:

```sh
cargo run --locked -p retro-mugen-packer -- import ../tiny-game ../tiny-game-packed
```

`../tiny-game-packed/data/select.def` now says `hero/hero.def`, and the file is at `chars/hero/hero.def`. The summary has three more lines, for the select cache, the online manifest and the report file. [What import does](#what-import-does) explains the first two.

## Commands

| Command | What it does |
|---|---|
| `import <game> <output>` | Writes `<output>`, a new or empty folder outside the game's own, ready for retro-mugen. Prints a summary and writes the full report to `<output>/retro-mugen-packer-report.txt`. |
| `check <game>` | Plans the same import, writes nothing, and prints the full report. It doesn't try the select cache or the online manifest, which `import` makes from the files it wrote. |
| `select-cache <folder>` | Updates a folder `import` already prepared. See below. |

Use `select-cache` after you edit the folder's `select.def`, change which sprites the motif's portraits show or add characters by hand, or when a newer version of the game doesn't read the cache there. It is the only command that writes into an existing folder: the cache, the motif's `select.cache` key when it lacks it, and `data/online.manifest`, worked out again. `import` already writes all of these.

`import` and `check` take these options, for unusual inputs only:

| Option | Meaning |
|---|---|
| `--root <path>` | The game folder to use when the input holds several games. The message that lists them gives their paths. |
| `--size-limit <megabytes>` | The most an archive may unpack to: 32768 (32 GB) when not given. |
| `--entry-limit <count>` | The most entries the input may hold: 1,000,000 when not given. |
| `--ratio-limit <ratio>` | The most an archive may unpack to for each of its own bytes: 100 when not given. |

| Exit status | `import` and `check` | `select-cache` |
|---|---|---|
| **0** | The game is ready. | Both the cache and the manifest were written. |
| **1** | The output was written (or would be, for `check`) but problems remain, listed in the report. | One of them wasn't written. The message says why. |
| **2** | The input can't be used or the output can't be written. The message says why. | The path isn't a folder. |

For status 1, problems are conflicts, missing files, files that couldn't be read and an online manifest that couldn't be written. Games often name files they don't have, so 1 is common and the game may still play. A select cache that couldn't be made is only a warning for `import`.

`--help` on the program or a command describes the same commands and options.

## The report

The summary counts each reference by its outcome. The report file lists every one that isn't
exact, with the file and line it is written on.

| Outcome | Meaning | What to do |
|---|---|---|
| exact | It named its file exactly. | Nothing. |
| repaired | It names its file now: renamed, rewritten, or both. The report lists each rename (`before -> after`) and each rewritten line (`file:line: before -> after`). | Nothing. |
| conflict | It can't be made to name its file. The report says why: two entries of one folder differ only in case and the reference spells neither (`A.sff` and `a.sff`); renaming to lowercase would give two entries one name; the path can't be rewritten (a line that isn't UTF-8 text, or a folder the search adds, such as `data/`); spelled again, it would reach another file first; or renaming its file would make another reference read that file instead of its own. | Rename or edit by hand in the game, then import again. |
| missing | No file of that name is where the game looks, in any case. When a file of that name is elsewhere, the report says where; it is never moved. | Usually nothing: games often name files they don't have. If the game shipped a `mugen.log`, the misses it lists are the game's own. Otherwise add the file. |
| names no file | Written on purpose to name none: a select list row written as a folder (`stages/`), or music without an extension. | Nothing. |
| placeholder | A select list row of one word that no character of the game is called (`blank`, `empty`, any other: no `.def` of that name is anywhere in the game), or music written `blank`. The game leaves such a cell empty, and games fill their grids with them. Counted in one line, not listed, and never a problem. A row whose character is in another folder is a missing file. (`randomselect` rows name no file and aren't counted.) | Nothing. |
| optional and absent | A file the engine does without: its own screens' fonts, the stage of a debug start, or a TrueType font the documentation says is looked for among Windows' own, which retro-mugen draws with a bundled face. | Nothing. |
| absent in one language | Named only in the section of a language other than the one `mugen.cfg` runs the game in, such as `[ja.Files]`, and not there. The game reads it only when the player picks that language. | Nothing, unless the game is to be played in that language: then add the file. |

It also lists files followed but not read, entries skipped while reading the input and why,
files not copied and why, and names that aren't ASCII: a zip archive without its UTF-8 flag gives
names in a code page it doesn't record, decoded as code page 437, so check those read as their
maker meant.

## What import does

A few names first. The *motif*, or screenpack, is the `system.def` that describes the game's menus and select screen. A *storyboard* is a scene such as an intro or an ending. The *fight screen* is the file with the life bars. The *select cache* and `data/online.manifest` are files the packer adds, explained in steps 6 and 7.

1. **Reads the input.** A folder is read as it is. Archives are read entry by entry, by
   pure-Rust libraries (`zip`, `sevenz-rust2`, `rars`, every RAR version from 1.3 to 7); no
   external program is run.
2. **Finds the game**: the folder holding `data/mugen.cfg`, its names matched ignoring case, at
   any depth. With several, it stops and lists them (`--root` picks one). With none, it says what
   the input holds and stops.
3. **Follows the game's references** from `data/mugen.cfg`, by where each key is written: the
   motif, its fonts, music, backgrounds, storyboards, select list and fight screen; the select
   list's characters (`kfm` being `chars/kfm/kfm.def`), stages and music; each character's
   `[Files]` (state files, `.txt` ones included, and palettes) and its intro and ending; each
   stage's sprites and music; each storyboard's sprites, sounds, fonts, music and backgrounds;
   the glyphs of FNT v2 fonts; and the engine's own files. Sections in every language
   (`[ja.Files]`) are followed, since a player may choose any. Each path is looked for where the
   game looks for it, by the search rules of retro-mugen's own loaders.

   **Music is written again where retro-mugen reads it.** The game looks for music in several
   places, as Ikemen-GO does: the folder of the file that names it, the game folder, then
   `data/`, each before its `sound/` folder. retro-mugen reads music from one place, so a game
   served on the web isn't asked for each in turn: a motif's and a stage's music from the game
   folder, a storyboard's from the storyboard's folder. The import searches as the game does,
   and music found elsewhere is written again as its path from there: a stage's
   `bgmusic = song.mp3` beside it becomes `bgmusic = stages/bridge/song.mp3`.

   **Characters written as archives are unpacked.** The select list may name a character packed
   in an archive in `chars/`: `suave.zip` for `suave.def` inside `chars/suave.zip`, or
   `suave.zip:newsuave.def` for another definition inside it. When `suave.zip` has no `suave.def`
   at its top, `suave/suave.def` inside it is used, as in Ikemen-GO, so an archive of the
   character's whole folder works too. retro-mugen reads characters from folders only, so each
   archive a row names is unpacked into a folder of the archive's own name, `chars/suave.zip/`,
   and the row is written again as the path of its definition there, `suave.zip/suave.def`. Only
   `.zip` is unpacked, as in M.U.G.E.N and Ikemen-GO, and an archive written outside `chars/`
   (with `..`) isn't unpacked. The archive itself isn't copied. One that can't be read stays
   packed, and its row is a missing file; the report says why. Its entries are read as an input's
   are: encrypted ones are skipped and listed. Running `import` on the output finds folders only,
   and unpacks nothing.
4. **Repairs the case**, by one rule:
   - a reference that names its file exactly is left as it is;
   - otherwise, when it reaches a file ignoring case, every file or folder on the way whose name
     differs from what is written is **renamed to lowercase**;
   - then every reference whose written parts differ from the final names is **rewritten** to
     them, even one that was exact before but goes through a renamed folder.

   A rewrite changes only that path's bytes on its line: the file's encoding, comments, other
   bytes and Windows line endings stay. Running `import` on its own output changes nothing.
5. **Copies what the game needs**, the files its references reach, under their final names.
   See [what is never copied](#what-is-never-copied).
6. **Writes the select cache**: what the select and versus screens show of every character, in
   one file, so they needn't open each character's files. It goes where the motif's `[Files] select.cache`
   points, found as the game looks for it: beside the motif when the motif names none, and then
   each of the motif's `[Files]` sections (`[ja.Files]` too) gains the line
   `select.cache = select.cache`, with the file's own line endings. A key already there is left
   alone. A character whose `.def` or sprite file is missing is left out of the cache, and the
   report lists it: the game reads it from its own files. A character whose portrait doesn't
   decode is left out too. The cache replaces only what is already a select cache, as the disk
   itself has it: a key naming any other file (the roster, say, in any case, since `SELECT.DEF`
   is `select.def` where case doesn't matter), a link or a folder leaves it alone, and it is
   written only inside the game folder, links followed. A cache that can't be made at all is a
   warning, not a failure: the game works without one.
7. **Works out `data/online.manifest` again**, last, always: the import changed the game's
   files. The manifest describes those files, so online play can check quickly that two players
   have the same game. The game takes a shipped manifest as it is, without reading its files
   again.
8. **Writes the report.**

## What is never copied

- **Programs, scripts and web pages**, whatever references them: `exe`, `dll`, `bat`, `com`,
  `scr`, `ps1`, `vbs`, `js`, `msi`, `lnk`, `html`, `jar`, `sh`, `reg` and the like. Nothing
  shipped with a game is run.
- **Anything the game doesn't name.** Only the files a reference reaches are copied, and those
  of a conflict, which are yours to choose between. A game folder also holds what only
  M.U.G.E.N's own program needs (its libraries' notes and settings, its Lua and shader files)
  and what its maker left behind: a motif the game doesn't use, characters and stages no select
  list names, palettes no character lists, notes. None of it is needed to play in retro-mugen, so
  none is copied. The report lists every file left out, in two groups: files M.U.G.E.N reads
  that nothing names, and the rest.
- **Links**: symbolic links, Windows reparse points, and an archive's hard links. Devices, pipes
  and encrypted entries neither.
- **Names that would land outside the output**: absolute paths, a part holding `:` (a drive
  letter or a Windows stream, anywhere in the name), a `..` part, NUL characters. Both `\` and
  `/` separate a name's parts. Every file the tool writes, the select cache wherever the motif
  points it, goes through one check that each part is a plain name inside the output.
- **Files outside the game folder**, and the game's own `data/online.manifest`, which is worked
  out again.

No file is made executable, and no file is overwritten.

## Limits

- Case is compared for ASCII letters only; names that differ in other letters' case are different
  names.
- Only the references the packer knows are followed, and only what they reach is copied. A key
  retro-mugen doesn't read isn't followed, so a file only such a key names is left out; the report
  lists it. Play the output to be sure: the title, the select screen, a fight, and the endings.
- A RAR archive split into volumes isn't read: join it first. An encrypted archive isn't read,
  nor a zip naming one file twice, since which copy is meant can't be told.
- An archive is refused when it would unpack to more than the limits above, counting every
  entry it stores, and in a solid archive what it unpacks of the entries left out. Its
  decoders are held to the memory a real game's archive needs: 1536 MB for a 7z dictionary, 1 GB
  for a RAR one. The definitions read to plan the import are held to
  512 MB together.
- Character archives are held in memory while they are unpacked: 1024 MB of them together. Those
  beyond stay packed, and the report lists them. Each is held to the limits above, as an input
  is.

## Further reading

- See the commands from the checkout with `cargo run --locked -p retro-mugen-packer -- --help`. [Command definitions](src/command_line.rs) · [Map of the source](src/main.rs)
- Pack a game step by step, or update one you packed. [Game packer guide](https://jefersondaniel.com/retro-mugen/reference/tools/packer/)
- Write the select list the packer follows. [`select.def` reference](https://jefersondaniel.com/retro-mugen/reference/game-files/select-def/)
- Load a game's files in your own program, or find another part of the engine. [mugen-file-system](../mugen-file-system/) · [Workspace crate map](../../README.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
