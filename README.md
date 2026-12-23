# retro-mugen

A M.U.G.E.N 1.1–compatible engine, written in Rust.

- Plays games made for M.U.G.E.N 1.1.
- Runs on desktop, the web, Android and libretro.
- Adds online play and its own computer players.

## What it plays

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

It runs on retro-game-engine, fetched from crates.io as
[`rge-engine`](https://crates.io/crates/rge-engine). A plain `git clone` builds.

## Documentation

The documentation site, with a demo that plays in the browser, is at
<https://jefersondaniel.com/retro-mugen/>. It shows how to run a game, how to edit one, and what
every file and setting does. Its source is in [`docs/`](docs/README.md).

## M.U.G.E.N content

retro-mugen ships no M.U.G.E.N content. Point it at a content folder: the folder that holds
`data/mugen.cfg`, such as a M.U.G.E.N 1.1 installation.

Paths in content files are case-sensitive.

### Preparing a game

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
[`crates/retro-mugen-packer`](crates/retro-mugen-packer/README.md).

## Run

### Desktop

Linux needs the ALSA and udev development packages.

```sh
cargo run -p retro-mugen --features native -- --content /path/to/mugen
```

### Web

Needs the `wasm32-unknown-unknown` target and the `wasm-bindgen` CLI at the version in
`Cargo.lock`.

```sh
crates/retro-mugen/web/build.sh
ln -s /path/to/mugen crates/retro-mugen/web/content
python3 crates/retro-mugen/web/serve.py --port 3000
```

**Serve with HTTP `Range` support.** Sprite files are read in parts: the select screen reads only
the portraits it shows, and a fight reads the rest in one request.

- `serve.py` answers `Range` requests and `304 Not Modified`.
- `python3 -m http.server` ignores `Range`, so each first portrait downloads the whole sprite
  file.
- On a real site, nginx, Apache, Caddy and common static hosts answer `Range` by default.
- Don't compress `.sff` and `.snd` files on the fly: a compressed reply can't answer a range.
- Paths are case-sensitive.
- The engine's `asset-index.txt` isn't needed. The game never lists folders.

**Fights need Web Workers.** The computer players' knowledge of each character is worked out in
the background while a fight loads.

- Deploy the whole `pkg` folder, `snippets/` included: the workers load it too.
- Don't block module workers with a content security policy.
- A browser without them shows the menus, says it isn't supported, and starts no fight.

### Android

Build the library with the engine's [`rge-cli`](https://crates.io/crates/rge-cli), at the
engine's version. It sets up the NDK.

- Needs the Android SDK with an NDK. Set `ANDROID_HOME` and `ANDROID_NDK_HOME` as its
  documentation describes.
- 32-bit builds target `thumbv7neon-linux-androideabi`, which assumes NEON:
  `rustup target add thumbv7neon-linux-androideabi`.

```sh
cargo install rge-cli --version 0.11.1 --locked
cargo rge android-cargo build --release \
  --target thumbv7neon-linux-androideabi -p retro-mugen --features native --lib
```

There is no APK packaging step yet. `cargo rge apk` packages a game's own asset folders, and this
game ships no content. When it comes, the package must store `.sff` files uncompressed
(`--no-compress sff`): seeking inside a compressed asset inflates it from the start every time.

### Libretro

Needs a frontend with an OpenGL or OpenGL ES video driver, such as RetroArch with its `gl`
driver. The `.rge` file is an empty marker that tells the core where the content folder is.

```sh
cargo build -p retro-mugen --release --features libretro --lib
touch /path/to/mugen/retro-mugen.rge
retroarch -L target/release/libretro_mugen.so /path/to/mugen/retro-mugen.rge
```

The Flatpak build of RetroArch must be allowed to see both folders:

```sh
flatpak run --filesystem=/path/to/mugen --filesystem=$PWD org.libretro.RetroArch
```

RetroArch for Android (checked on 1.22.2) needs two settings:

- **The game file is hidden.** Turn on Load Content > File Browser > Filter by current core.
  RetroArch keeps the setting, and after the first run the game is in its history.
- **The screen follows the phone.** Held upright, the fight is drawn at the top with black below.
  To keep it in landscape:
  1. With the game running, set Settings > Video > Output > Screen Orientation to `90 deg`.
  2. Save with Quick Menu > Overrides > Save Core Overrides. RetroArch writes it to
     `RetroArch/config/retro-mugen/retro-mugen.cfg`.
  3. Close the game and load it again.

  Leave it at `Normal` on a TV or a tablet that is landscape when upright (from RetroArch's
  source; not tried). RetroArch's menu stays in portrait after the game closes, until RetroArch
  restarts or the game loads again.

A core can't ask the frontend for either.

## Controls

| | Keyboard (player 1's stock keys) | Gamepad (default layout) | Libretro RetroPad |
|---|---|---|---|
| Move | Arrow keys | D-pad or left stick | D-pad or left stick |
| A / B / C | `,` `.` `/` | South / East / right shoulder | B / A / R |
| X / Y / Z | `l` `;` `'` | West / North / left shoulder | Y / X / L |
| Start | Enter | Select (Back, View, Share) | Select |
| Pause | Pause | Start, or a remote's Menu | Start or R3 |
| Confirm, in menus | A B C X Y Z or Start | South | B |
| Back, in menus | Esc | East, or Back on Android | A, or L3 |
| Leave a fight | Esc | Start, then East; or Back on Android | L3, or Start then A |
| Exit, on the title | Esc | Back, on Android | L3 |

Player 2 uses `W` `S` `A` `D` to move, `F` `G` `H` and `R` `T` `Y` for buttons and `U` for
Start, or the second gamepad, or RetroPad port 2. Pads take players in slot order: a lone pad is
player 1.

### Gamepads

- The layout follows Street Fighter II on the Super NES and leaves the triggers free.
- In menus, South confirms and East goes back, as on consoles.
- On the select screen, every button but East picks its own palette.
- East does nothing on the title, so a stray press can't quit.
- In a fight East is B, so leave with Start first, then East. Only the pad that paused can
  leave.
- Player 1 leads Team Co-op and Survival Co-op, whoever chose the mode: only player 1's pad
  goes back from the select and versus screens, or answers the continue screen, with East.

### Changing controls

- In the game: **Options → Input Config**, then Key Config or Joystick Config.
- Config all asks for every button of a column. Choosing a button's own row changes that one alone.
- **Options File** on the options screen keeps them, with the other options, in the host's storage
  for this game: press right to show Save, then choose it. `mugen.cfg` is never written.
- `mugen.cfg` also takes names:
  - `[P1 Keys]` and `[P2 Keys]`: key names (`Jump = ArrowUp`, `A = KeyL`) as well as the old
    numbers.
  - `[P1 Joystick]` and `[P2 Joystick]`: pad names (`A = South`, `C = RightShoulder`,
    `Jump = LeftY-`).
- A connected pad always works, whatever `Joystick.type` says. Only the Joystick row of Input
  Config turns it off.
- The title and the options screen always take the stock keys and the default pad layout, so
  nobody gets locked out.
- On libretro, remap the RetroPad in the frontend's menu.

### Android

- Two gamepads drive players 1 and 2.
- A TV remote drives player 1 until a pad connects. Its center button is South, Back goes back
  and Menu pauses.

## Play logs

On desktop, the game can record each match, so how the computer played can be studied later.
It records nothing unless asked, with `--play-logs` on the command line:

```sh
cargo run -p retro-mugen --features native -- --content /path/to/mugen --play-logs
```

- The last 12 matches are kept, one file each: `play-log-000001.bin` and so on.
- They are in the game's saved-data folder:

| System | Folder |
|---|---|
| Linux | `~/.local/share/mugen-engine/` (or `$XDG_DATA_HOME/mugen-engine/`) |
| Windows | `%APPDATA%\mugen-engine\` |
| macOS | `~/Library/Application Support/mugen-engine/` |

Each file is text, one JSON object per line. It holds:

- the mode, each team's style, the stage, and the characters by name and author;
- what each person held, tick by tick;
- the players' states and life;
- what the computer decided, against whom, what it expected and what happened;
- at each round's end, what it learned of each opponent's habits.

The first line gives the format's version, currently 4. The documentation of
`retro_mugen_game::PlayLog` explains each field.

A log names neither the device nor the player. To help tune the computer players, play some
matches with `--play-logs` and send the files, with a word on how they felt.

Demo matches aren't recorded. Phones, consoles and browsers record nothing.

## Test

```sh
cargo test --workspace
# Also check against real content (skipped when the variable is not set):
RETRO_MUGEN_CONTENT=/path/to/mugen cargo test --workspace
# Make the tests of mugen-ai and retro-mugen-game that need it fail without it instead:
RETRO_MUGEN_REQUIRE_CONTENT=1 RETRO_MUGEN_CONTENT=/path/to/mugen cargo test -p mugen-ai -p retro-mugen-game
# Also compare partial reads over any other folder of sprite files:
RETRO_MUGEN_EXTRA_CONTENT=/path/to/characters cargo test -p mugen-sprites --test partial_reads
```

- Format with `cargo fmt`.
- Unit tests build small synthetic files in code.
- `test-content/` holds content made for this repository, such as a motif with animated
  backgrounds.

## Layout

```
retro-mugen/
├── README.md                this file
├── AGENTS.md                working rules for humans and AI agents
├── Cargo.toml               the workspace
├── LICENSE                  the MIT licence
├── THIRD-PARTY-NOTICES.md   licences of the work retro-mugen follows or uses
├── crates/                  the workspace's crates (below)
├── docs/                    the documentation site
├── scripts/                 repository chores, such as refreshing THIRD-PARTY-NOTICES.md
└── test-content/            content made for this repository
```

- `mugen-*`: reusable crates that read and run M.U.G.E.N data, with no engine dependency.
- `netplay*` and `lobby-service`: online play.
- `retro-mugen` and `retro-mugen-*`: the game.

## License

retro-mugen is licensed under the [MIT licence](LICENSE).

Bundled fonts keep their own licences, in `crates/retro-mugen-engine-host/fonts/`. The licences
of Ikemen-GO, whose logic parts of the game follow, and of every Rust crate the programs use are in
[`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md); `scripts/list-third-party-licences.sh` refreshes
the crates' part after a change to `Cargo.lock`.

M.U.G.E.N is a trademark of Elecbyte. retro-mugen is an independent project.
