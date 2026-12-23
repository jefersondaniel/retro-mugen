---
title: Make a stage from one picture
description: Make your first M.U.G.E.N stage with one background picture, from its .def file to a fight on it.
---

In this lesson you make a dojo with one background picture and fight in it. You learn how a stage's
text file, its picture and the roster work together.

![Two fighters in the finished stage, a dojo with a wooden floor and paper
windows.](../../../assets/lessons/dojo.webp)

You need a game that [runs in retro-mugen](../../play/). If you packed it, work in the packed copy.

## 1. Get the picture

The pictures of a stage are in a sprite file, with the extension `.sff`. Download
[dojo.sff](../../examples/dojo.sff) and put it in the game's `stages` folder.

It contains one picture, 640 pixels wide and 300 high. Each picture in a sprite file has two
numbers, its group and its number in the group. This one is sprite `0,0`. It also has an **axis**,
the point the engine uses to place it. Here, the axis is in the middle of the width, 40 pixels below
the top.

## 2. Create dojo.def

Create a text file called `dojo.def` in the `stages` folder, with this text. You can also [download
it](../../examples/dojo.def).

```ini
[Info]
name = "Dojo"
displayname = "Dojo"
mugenversion = 1.1
author = "Your name"

[Camera]
boundleft = -150
boundright = 150
boundhigh = -22
boundlow = 0
tension = 60

[StageInfo]
zoffset = 200
localcoord = 320, 240

[BGdef]
spr = dojo.sff

[BG Floor]
type = normal
spriteno = 0,0
start = 0,0
delta = 1,1
```

- **`[Info]`** gives the stage its name. Players see `displayname`.
- **`[Camera]`** says how far the camera can move: 150 units to each side and 22 up.
- **`[StageInfo]`** sets the size of the view, 320 × 240 units, and the height of the floor.
- **`[BGdef]`** names the sprite file.
- **`[BG Floor]`** shows sprite `0,0`. `start = 0,0` puts its axis in the middle of the screen's top
  edge. With `delta = 1,1`, it moves with the camera at the same rate as the floor.

## 3. Add the stage to the game

1. [Find the roster your game uses](../../reference/game-files/select-def/#find-the-file), the list
   of characters and stages, and open it in a text editor. In many games it is `data/select.def`.
2. Find the section `[ExtraStages]`. If the game has one for its language, such as
   `[ja.ExtraStages]`, edit that one instead.
3. Add this line, then save the file:

   ```ini
   stages/dojo.def
   ```

4. If you packed the game, [update it](../../reference/tools/packer/#update-a-packed-game):

   ```sh
   retro-mugen-packer select-cache ~/games/MyGame-packed
   ```

## 4. Fight in it

1. Start the game again, or reload the page in a browser.
2. Choose **Training** on the title menu, then choose two characters with the comma key, or with the
   bottom face button of a gamepad. Enter doesn't choose characters.
3. Press Right or Left until the stage's name is **Dojo**, then press the same button.

Walk to both sides and jump. The camera follows you, and the picture always fills the screen.

## 5. Change the floor

`zoffset` sets how far below the top of the view the fighters stand. In `dojo.def`, change it from
`200` to `180`, save the file and start the game again. The fighters now stand 20 units higher,
nearer to the back wall. Then set it to `200` again.

If you change a stage's `.def` file in a packed game and play online, [update the packed
game](../../reference/tools/packer/#update-a-packed-game) before your next match.

## If something looks wrong

| What you see | What to check |
|---|---|
| The stage isn't in the list | The line in `[ExtraStages]` and the names of the files, including uppercase and lowercase letters. |
| The fight doesn't start | `dojo.sff` must be beside `dojo.def`. |
| The fighters float or sink | `zoffset`. |
| The picture isn't centred | The axis of the sprite, if you use your own picture. |
| An empty area appears at a side | The picture must cover everything the camera can show: 320 units, plus 150 on each side, is 620. |

## Make it your own

- **Use your own picture.** With the camera of this lesson, the picture must reach at least 310
  pixels to each side of its axis, 22 above it and 240 below it. The easiest way is to copy
  `dojo.sff`: a picture 640 pixels wide and 300 high, with its axis 320 pixels from the left and 40
  from the top. Save it as sprite `0,0` of an `.sff` file, with a sprite editor such as Fighter
  Factory. [Sprites (.sff)](../../reference/formats/sprites/) lists the kinds of file that work.
- **Add music.** Put a file in `sound` and name it in the [`[Music]`
  section](../../reference/stages/#music-music) of the stage.
- **Add depth or movement.** [Backgrounds](../../reference/formats/backgrounds/) shows how to add
  layers that move at different speeds.
- **Change the camera.** [Stage camera](../../reference/stages/camera/) explains when it follows a
  player and when it zooms.
