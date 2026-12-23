---
title: Add a character
description: Install a character you downloaded in a M.U.G.E.N game, step by step, and find out why a character is missing.
---

In this lesson you add a fighter to your game. First you copy the character's files into the `chars`
folder. Then you add the character to the **roster**, the list of fighters and stages the game
offers.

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

## 2. Add the character to the roster

1. [Find the roster your game uses](../../reference/game-files/select-def/#find-the-file) and open
   it in a text editor. In many games it is `data/select.def`.
2. Find the section `[Characters]`. If the game has one for its language, such as `[ja.Characters]`
   for Japanese, edit that one instead.
3. Below the other characters, add a line with the name of your character's folder:

   ```ini
   hero
   ```

4. Save the file.

The game now looks for `chars/hero/hero.def`. If the folder is `hero` but the file is called
`hero-v2.def`, write this line instead:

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
new character has a cell after the others. Move the cursor to it and choose it with the comma key,
or with the bottom face button of a gamepad. Enter doesn't choose characters.

## If the character is missing

- **The cell is empty.** Compare the line in the roster with the names of the folder and the `.def`
  file, including uppercase and lowercase letters. Then open the `.def` file and check that `sprite`
  in `[Files]` names a sprite file that exists.
- **There is no new cell.** Check that you edited the roster the game uses. The grid may also be
  full: add rows or columns in
  [`[Select Info]`](../../reference/screenpacks/character-select/#grid).
- **You can choose the character, but it has no portrait.** Check [which portrait the screenpack
  asks for](../../reference/screenpacks/character-select/#if-a-character-is-missing) and whether the
  character's sprite file contains it.
- **The fight doesn't start, or the character looks wrong.** See [What stops a character from
  loading](../../reference/characters/#what-stops-a-character-from-loading).

## What to change next

- [Roster (select.def)](../../reference/game-files/select-def/#characters): give the character a
  stage and music, or choose when you meet it in Arcade mode.
- [Character palettes](../../reference/characters/palettes/): add a second set of colours.
- [Character constants](../../reference/characters/constants/): change its life, speed and jump.
- [Character states](../../reference/characters/states/): see how a move works.
