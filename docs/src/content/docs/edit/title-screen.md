---
title: Change the title screen
description: Rename an item of the main menu and play your own music on the title screen of a M.U.G.E.N game.
---

In this lesson you rename one item of the main menu and give the title screen new music. You learn
how to find the screenpack your game uses, change a setting and add a file.

![The title screen of a M.U.G.E.N game. The second item of the menu now says
VERSUS.](../../../assets/lessons/title-screen.webp)

You need a game that [runs in retro-mugen](../../play/) and a music file in MP3 format.

## 1. Find the right system.def

A game can contain several screenpacks, but it uses only one.

1. Open `data/mugen.cfg` in a text editor.
2. In the `[Options]` section, look for `motif`:

   ```ini
   motif = data/mugen1/system.def
   ```

3. Open the file it names. The rest of this lesson changes that file.

## 2. Rename the menu item

1. Find the section `[Title Info]`.
2. In it, find the key `menu.itemname.versus`. It names the item for a fight between two players.
3. Change the text between the quotation marks:

   ```ini
   menu.itemname.versus = "VERSUS"
   ```

If the key isn't there, add the line inside the section. Don't write a second `[Title Info]`.

## 3. Change the music

1. Copy your music file to the `sound` folder of the game, with the name `title.mp3`. Create the
   folder if there is none.
2. In `system.def`, find the section `[Music]` and its key `title.bgm`. Write the path of your file:

   ```ini
   title.bgm = sound/title.mp3
   ```

The path starts at the game folder, not at the folder of `system.def`.

## 4. Check the title screen

Close the game and start it again. In a browser, reload the page. The menu says VERSUS, and your
music plays.

## If nothing changes

- **You edited another copy.** If you packed the game, change the packed copy, which is the one you
  run.
- **You edited another screenpack.** Check `motif` in `data/mugen.cfg` again.
- **The game uses another language.** If `Language` in `mugen.cfg` is `ja`, for example, a section
  called `[ja.Title Info]` replaces `[Title Info]`. Change it there.
- **Only the music is missing.** The name in `title.bgm` must match the file, including uppercase
  and lowercase letters. `Title.mp3` and `title.mp3` are different files.

## What to change next

- [Title screen](../../reference/screenpacks/title-screen/): hide or rename the other items, move
  the menu and change its background.
- [Screen layout](../../reference/screenpacks/layout/): move or resize any picture or text.
- [Files used by system.def](../../reference/screenpacks/system-def/#music): the music of the other
  screens, its volume and its loop.
