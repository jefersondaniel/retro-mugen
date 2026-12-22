---
title: Run your M.U.G.E.N game
description: Pack an existing M.U.G.E.N game and run it on retro-mugen.
---

You have a game made for M.U.G.E.N 1.1, as a folder or an archive, and you want to play it on
retro-mugen. This guide takes one game, `MyGame`, from start to finish: you pack it into a new
folder, `MyGame-packed`, run that folder on each host, and check what is missing.

## What you need

- **The game.** A folder, or a `.zip`, `.7z` or `.rar` archive of one. Somewhere inside it is
  `data/mugen.cfg`: the folder that holds `data/` is the game. Here it is `~/games/MyGame`.
- **retro-mugen's source.** There are no ready-made downloads yet: you build the program
  yourself. Clone the [repository](https://github.com/jefersondaniel/retro-mugen) with git, or
  download GitHub's source archive. Either one tells the build which version it is, which online
  play needs.
- **Rust.** Install it with [rustup](https://rustup.rs). Each host below names anything else it
  needs.

Run every command below from the folder of retro-mugen's source.

## 1. Pack the game

**Why.** retro-mugen reads every path with its case exact, as Linux, Android and web servers do.
A game made on Windows, where case never mattered, often writes `chars/Hero/Hero.def` for a file
stored as `Chars/hero/HERO.DEF`. M.U.G.E.N finds it; retro-mugen doesn't, and the character, stage
or sound is lost. The **packer** finds every path the game writes and makes each one name its file
exactly.

1. Build the packer once:

   ```sh
   cargo install --path crates/retro-mugen-packer --locked
   ```

2. Pack the game. Give it the folder or the archive, and a folder to write to that doesn't exist
   yet or is empty:

   ```sh
   retro-mugen-packer import ~/games/MyGame ~/games/MyGame-packed
   ```

3. Read the summary it prints. It looks like this, with your game's numbers:

   ```text
   game folder: .
   references: 80 — 71 exact, 3 repaired, 0 conflicts, 2 missing, 0 naming no file, 4 optional and absent, 0 absent in one language
   changes: 2 renamed, 3 lines rewritten
   files: 54 copied (4 MB), 174 not copied, 0 entries skipped, 0 outside the game folder
   select cache: data/mugen1/select.cache written, 2 characters; `select.cache` added to data/mugen1/system.def's [Files]
   online manifest: data/online.manifest written, 7 entries, 0 of them for missing files
   report: /home/you/games/MyGame-packed/retro-mugen-packer-report.txt
   ```

`MyGame` itself is never changed. `MyGame-packed` holds:

| What | Why |
|---|---|
| The game's files, each path matching its file exactly | So every host finds them. Only the files the game names are copied, and never programs or scripts. |
| `select.cache`, beside the motif, named in its `[Files]` section | The select and versus screens read every portrait from this one file, so they open faster, above all on the web. |
| `data/online.manifest` | What [online play](../online-play/) compares between two players, worked out ahead of time. |
| `retro-mugen-packer-report.txt` | Everything the packer changed, and everything it couldn't find. |

The packer ends with a status: **0** the game is ready; **1** the folder is written, but the
report lists problems; **2** nothing could be written, and the message says why. A status of 1
is common: many games name music they don't ship.

:::tip
`retro-mugen-packer check ~/games/MyGame` does the same work, writes nothing, and prints the whole
report. If you change `MyGame-packed` later, for example you edit `select.def` or add a character
by hand, run `retro-mugen-packer select-cache ~/games/MyGame-packed`: it writes the select cache
and the online manifest again.
:::

Every command and option is in the [packer](../../reference/engine/packer/) reference.

## 2. Run it

Each host is pointed at `MyGame-packed`, the folder that holds `data/mugen.cfg`.

### Desktop

On Linux, install the ALSA and udev development packages first (`libasound2-dev` and
`libudev-dev` on Debian and Ubuntu). Then:

```sh
cargo run -p retro-mugen --features native --release -- --content ~/games/MyGame-packed
```

- `--content` names the game folder. Without it, the program uses the folder it was started in.
- `--release` builds the fast version of the program, which fights need.
- Other options are in [Command line and environment](../../reference/engine/command-line-and-environment/).

Your options and controls are saved for this game in the system's saved-data folder (on Linux,
`~/.local/share/mugen-engine/`). `mugen.cfg` is never written. More in
[Saved settings](../../reference/engine/saved-settings/).

### Web

The game runs in a browser, from any web server. You need the `wasm32-unknown-unknown` target
(`rustup target add wasm32-unknown-unknown`) and the `wasm-bindgen` CLI, at the version
`Cargo.lock` names.

1. Build the page:

   ```sh
   crates/retro-mugen/web/build.sh
   ```

2. Put the game beside it, as `content`:

   ```sh
   ln -s ~/games/MyGame-packed crates/retro-mugen/web/content
   ```

3. Serve the folder:

   ```sh
   python3 crates/retro-mugen/web/serve.py --port 3000
   ```

4. Open `http://localhost:3000/`.

To put it on a real site, copy `crates/retro-mugen/web` with its whole `pkg` folder, and the game
in `content`.

- The server must answer HTTP `Range` requests. nginx, Apache and Caddy do.
- It must not compress `.sff` and `.snd` files on the fly.
- Fights need Web Workers. A browser without them shows the menus and starts no fight; its
  console says why.

### Libretro

A libretro frontend, such as RetroArch, runs the game as a **core**: a library the frontend
loads. It needs an OpenGL or OpenGL ES video driver (RetroArch's `gl`).

1. Build the core:

   ```sh
   cargo build -p retro-mugen --release --features libretro --lib
   ```

2. Put an empty `retro-mugen.rge` file in the game folder. The frontend loads this file, and the
   core reads the game from the folder it is in:

   ```sh
   touch ~/games/MyGame-packed/retro-mugen.rge
   ```

3. Load it:

   ```sh
   retroarch -L target/release/libretro_mugen.so ~/games/MyGame-packed/retro-mugen.rge
   ```

RetroArch's Flatpak build and RetroArch for Android need a few settings, listed in the
[README](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/README.md#libretro).
The core has no online play.

### Android

There is no Android app to install yet. Developers can build the program's library for Android, as
the [README](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/README.md#android)
shows, but no step packs it with a game into an app yet. On a phone today, the game plays through
RetroArch for Android and the libretro core.

## 3. Check what is missing

### The packer's report

Open `MyGame-packed/retro-mugen-packer-report.txt`. It lists every path that wasn't exact, with the
file and line that writes it. Two outcomes may need you:

| Outcome | What to do |
|---|---|
| **conflict**: the path can't be made to name its file, for example when `A.sff` and `a.sff` are in one folder | Rename the file or edit the line in `MyGame`, then pack again. |
| **missing**: no file of that name is where the game looks, in any case | Usually nothing: games often name files they don't have, such as a stage's music. If the game came with a `mugen.log`, the misses it lists are the game's own. Otherwise add the file to `MyGame` and pack again. |

Every other outcome (repaired, names no file, placeholder, optional and absent, absent in one
language) needs nothing. The [packer](../../reference/engine/packer/) reference explains each.

The packer follows only the paths retro-mugen reads. So play the packed game once to be sure: the
title, the select screen, a fight, and an ending.

### Warnings while it plays

When the game looks for a file and doesn't find it, it goes on without it and writes one
**warning** to the host's log, naming every place it looked:

```text
[WARN retro_mugen::events] the sound file of data/logo.def is missing, so it is left out; looked for data/logo.snd, logo.snd
```

No host shows warnings on the game's screen. Here is where to read them:

| Host | Where warnings go |
|---|---|
| Desktop | The terminal you started the game from. |
| Web | The browser's developer console (F12 in most browsers). |
| Libretro | The frontend's log. In RetroArch, turn on Settings > Logging > Logging Verbosity. |
| Android | The system log, for developers: `adb logcat -s engine`. |

A file the game can't do without, such as the motif or `select.def`, stops the game instead. The
error goes to the same place. A libretro frontend also shows it on the screen.

[Source: missing-file warnings](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/mugen-file-system/src/missing_file.rs#L43-L62),
[where the program logs them](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen/src/events.rs#L99-L100).

## What doesn't work yet

Most of M.U.G.E.N 1.1 plays, but not everything. [What it plays](../../what-it-plays/) lists the
modes, the hosts, and what isn't built yet.
