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

These are some of the files of a game with one character and one extra stage.

```text
MyGame/
├── data/
│   ├── mugen.cfg          the game's settings
│   ├── select.def         the list of characters and stages
│   └── mugen1/
│       ├── system.def     the menus and screens
│       └── fight.def      the life bars and the timer
├── chars/
│   └── kfm/               one folder for each character
│       ├── kfm.def
│       └── …
├── stages/
│   ├── dojo.def           two files for each stage
│   └── dojo.sff
├── sound/                 music
└── font/                  fonts
```

Your game can use other names and folders. To find the files it really uses, follow the names
written inside its files, starting with `mugen.cfg`.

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

## Follow the screenpack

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

These names have no folder. The engine looks beside `system.def` first, then in the game folder,
then in `data/`. In this example it finds `fight.def` in `data/mugen1/` and `select.def` in `data/`.

So to add a fighter, you edit `select.def`. To move the boxes that show the fighters, you edit
`system.def`. [How screenpacks work](../reference/screenpacks/) shows which section belongs to each
screen.

## Find a character

Each character has a folder in `chars/`. The line `kfm` in `select.def` points to
`chars/kfm/kfm.def`, and that file names the character's other files.

| File | What it contains |
|---|---|
| `.cns` | Settings such as life and speed, and what each action does |
| `.cmd` | The button combinations and the moves they start |
| `.air` | The animations, which show pictures one after another |
| `.sff` | The **sprites**, the pictures themselves |
| `.act` | A set of colours for the sprites |
| `.snd` | The sound effects |

Some characters use several files for their actions, or keep their colours inside the sprite file.
[How characters load](../reference/characters/) lists every file and what it is for.

## Find a stage

A **stage** is the place where the fighters stand and move. `stages/dojo.def` describes its floor,
camera and background, and names `dojo.sff`, which contains the pictures. The game offers the stage
when `select.def` lists it.

## Make your first change

Each lesson takes one change from start to finish. You can do them in any order.

1. [Change the title screen](title-screen/): rename a menu item and give the menu new music.
2. [Add a character](add-a-character/): put a fighter you downloaded into the game.
3. [Make a stage from one picture](make-a-stage/): with a picture we give you.

If you already know what you want to edit, [find the file or setting](../reference/).
