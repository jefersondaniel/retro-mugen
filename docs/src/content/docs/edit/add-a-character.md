---
title: Add a character
description: Install a character you downloaded in a M.U.G.E.N game, step by step, and find out why a character is missing.
---

In this lesson you add a fighter to your game. It takes two things: the character's **files** in the
`chars` folder, and a **line** in the roster that tells the game to offer it.

You need a game that [runs in retro-mugen](../../play/) and a character made for M.U.G.E.N, which
usually comes as a `.zip` file. This lesson calls the character `hero`. Use your character's name
instead.

## 1. Copy the character's folder

1. Extract the character's `.zip` file.
2. Find the folder that contains the `.def` file with the character's name, such as `hero.def`.
3. Copy that whole folder into `chars`. If you packed the game, use the packed copy.

```text
chars/
└── hero/
    ├── hero.def
    ├── hero.cns
    ├── hero.cmd
    ├── hero.air
    ├── hero.sff
    └── hero.snd
```

Your character may have more files or other names. Keep all of them.

The folder and the `.def` file should have the same name. If they don't, see [the next
step](#2-add-the-character-to-the-roster).

## 2. Add the character to the roster

The roster is in `select.def`. It is usually `data/select.def`, or in the folder of your
screenpack's `system.def`.

1. Open `select.def` in a text editor.
2. Find the section `[Characters]`.
3. Add a line with the name of the folder, below the characters that are already there:

   ```ini
   hero
   ```

The game now looks for `chars/hero/hero.def`. If the `.def` file has another name, write both:

```ini
hero/hero-v2.def
```

Use the same uppercase and lowercase letters as the names of the folder and the file.

## 3. Update a packed game

If you packed the game, run this command on the packed copy:

```sh
retro-mugen-packer select-cache ~/games/MyGame-packed
```

The character works without it, but the select screen then takes longer to open, and online play
compares an old list of files. See [Update a packed
game](../../reference/tools/packer/#update-a-packed-game).

## 4. Choose the character

Start the game again, or reload the page in a browser. Choose **Training** on the title menu. The
new character has a cell after the others. Move to it and press an attack button, such as `,` on the
keyboard. Enter doesn't choose characters.

## If the character is missing

- **The cell is empty.** The game didn't find the character's `.def` file, or that file names no
  sprite file. Compare the line in `select.def` with the real names, letter by letter.
- **There is no new cell.** The grid is full. Add rows or columns in
  [`[Select Info]`](../../reference/screenpacks/character-select/#grid), or remove a line you don't
  need.
- **The portrait is missing, but the character fights.** Its sprite file has no portrait where the
  screenpack looks for one.
- **The fight doesn't start, or the character looks wrong.** See [What stops a character from
  loading](../../reference/characters/#what-stops-a-character-from-loading).

## What to change next

- [Roster (select.def)](../../reference/game-files/select-def/#characters): give the character a
  stage and music, or choose when you meet it in Arcade mode.
- [Character palettes](../../reference/characters/palettes/): add a second set of colours.
- [Character constants](../../reference/characters/constants/): change its life, speed and jump.
- [Character states](../../reference/characters/states/): see how a move works.
