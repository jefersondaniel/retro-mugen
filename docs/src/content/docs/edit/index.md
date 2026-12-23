---
title: How a M.U.G.E.N game fits together
description: Find the files that control a game's settings, menus, characters, stages and fight screen, then make a first change.
---

A M.U.G.E.N game is a folder of files. retro-mugen reads them to find out which fighters you can
choose, where they fight and what the game looks like. You change most of a game by editing text
files, with any text editor.

Work in the folder you use to run the game. If you [packed the game](../play/#1-pack-the-game), that
is the packed copy. Make a copy of a file before you change it for the first time.

## Look inside the game folder

Here is part of a game with one character and one extra stage.

```text
MyGame/
├── data/
│   ├── mugen.cfg
│   ├── select.def
│   └── mugen1/
│       ├── system.def
│       └── fight.def
├── chars/
│   └── kfm/
│       ├── kfm.def
│       └── …
├── stages/
│   ├── dojo.def
│   └── dojo.sff
├── sound/
└── font/
```

The `data/` folder holds the settings and the menus. Each character has a folder in `chars/`. The
stages are in `stages/`, the music in `sound/` and the fonts in `font/`.

Your game can use other names and folders. To find the files it really uses, start with
`data/mugen.cfg` and follow the names written inside each file.

## Start with mugen.cfg

`data/mugen.cfg` sets the game's difficulty, size, round time, volume and controls. It also chooses
the **screenpack**: the files that give the game its menus, its screens and its fight display.
M.U.G.E.N calls it the **motif**.

Look for a line like this one:

```ini
[Options]
motif = data/mugen1/system.def
```

`[Options]` is a **section**, a group of related settings. `motif` is a **key**, the name of one
setting. The text after `=` is its **value**. Here, the value is the next file to open.

## Find the roster and the fight screen

`data/mugen1/system.def` is the screenpack's main file. It describes the title menu, the character
select screen and the other screens. Its `[Files]` section names more files:

```ini
[Files]
select = select.def
fight = fight.def
```

- **`select.def`** holds the **roster**, the list of characters and stages the game offers.
- **`fight.def`** describes the **fight screen**: the life bars, the timer and the announcements of
  each round.

Neither name includes a folder. The engine looks for each file beside `system.def` first, then at
the root of the game folder, then in `data/`. In this example it finds `fight.def` in `data/mugen1/`
and `select.def` in `data/`.

So to add a fighter, you edit `select.def`. To move the boxes that show the fighters, you edit
`system.def`. [How screenpacks work](../reference/screenpacks/) shows which section belongs to each
screen.

## Find a character

Each character has a folder in `chars/`. The line `kfm` in `select.def` points to
`chars/kfm/kfm.def`, and that file names the character's other files.

| File | What it contains |
|---|---|
| `.cns` | Settings such as life and speed, and often what the character does in each move |
| `.st` | More files that describe moves |
| `.cmd` | The button combinations and the moves they start |
| `.air` | The animations, which show pictures one after another |
| `.sff` | The **sprites**, the pictures themselves |
| `.act` | A set of colours for the sprites |
| `.snd` | The sound effects |

Not every character has all of them. Some keep their colours inside the sprite file, for example.
[How characters load](../reference/characters/) lists every file and what it is for.

## Find a stage

A **stage** is the place where the fighters stand and move. `stages/dojo.def` describes its floor,
camera and background, and names `dojo.sff`, which contains the pictures. To let players choose it,
add `stages/dojo.def` to `[ExtraStages]` in `select.def`.

## Make your first change

Each lesson takes one change from start to finish. You can do them in any order.

- [Change the title screen](title-screen/): rename a menu item and give the menu new music.
- [Add a character](add-a-character/): put a fighter you downloaded into the game.
- [Make a stage from one picture](make-a-stage/): with a picture we give you.

If you already know what you want to edit, [find the file or setting](../reference/).
