---
title: Change the title screen
description: Rename an item of the main menu and play your own music on the title screen of a M.U.G.E.N game.
---

In this lesson you rename one item of the main menu and give the title screen new music. You learn
how to find the screenpack your game uses, change a setting and add a file.

![The title screen of a M.U.G.E.N game. The second item of the menu now says
VERSUS.](../../../assets/lessons/title-screen.webp)

You need a game that [runs in retro-mugen](../../play/) and a music file in MP3 format. If you
packed the game, work in the packed copy. Make a copy of `system.def` before you edit it.

## 1. Find the right system.def

A game can contain several screenpacks, but it uses only one.

1. Open `data/mugen.cfg` in a text editor.
2. In the `[Options]` section, look for `motif`:

   ```ini
   motif = data/mugen1/system.def
   ```

3. Open the file it names. The rest of this lesson changes that file.

If `motif` is missing, open `data/mugen1/system.def`. If the file doesn't exist, the game uses
`data/system.def`.

## 2. Rename the menu item

1. Find the section `[Title Info]`.
2. In it, find the key `menu.itemname.versus`. It names the item for a fight between two players.
3. Change the text between the quotation marks:

   ```ini
   menu.itemname.versus = "VERSUS"
   ```

If the key isn't there, add the line inside the section. Don't write a second `[Title Info]`.

## 3. Change the music

1. Copy your music file to the `sound` folder of the game. Create the folder if there is none. Use a
   name that no other file there has. This lesson uses `my-title.mp3`.
2. In `system.def`, find the section `[Music]` and its key `title.bgm`. Write the path of your file:

   ```ini
   title.bgm = sound/my-title.mp3
   ```

   If the key isn't there, add it. If the section isn't there, add `[Music]` above it.
3. Save `system.def`.

The path starts at the game folder, not at the folder of `system.def`. The Options menu and the
online menus play this music too.

## 4. Check the title screen

Close the game and start it again. In a browser, reload the page. The menu says VERSUS, and your
music plays.

## If nothing changes

- **You edited another copy.** Change the files in the folder you run. If you packed the game, that
  is the packed copy.
- **You edited another screenpack.** Check `motif` in `data/mugen.cfg` again.
- **The game uses another language.** If `Language` in `mugen.cfg` is `ja`, for example, a section
  called `[ja.Title Info]` replaces `[Title Info]`, and `[ja.Music]` replaces `[Music]`. Make the
  change there.
- **Only the music is missing.** The name in `title.bgm` must match the file, including uppercase
  and lowercase letters. `My-Title.mp3` and `my-title.mp3` are different files.

## What to change next

- [Title screen](../../reference/screenpacks/title-screen/): hide or rename the other items, move
  the menu and change its background.
- [Screen layout](../../reference/screenpacks/layout/): move or resize any picture or text.
- [Files used by system.def](../../reference/screenpacks/system-def/#music): the music of the other
  screens, its volume and its loop.
