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
  edge. `delta = 1,1` makes it move with the camera, like something at the fighters' distance.

## 3. Add the stage to the game

1. Open the game's `select.def`. It is usually `data/select.def`, or in the folder of your
   screenpack's `system.def`.
2. Find the section `[ExtraStages]`.
3. Add this line to it:

   ```ini
   stages/dojo.def
   ```

4. If you packed the game, [update it](../../reference/tools/packer/#update-a-packed-game):

   ```sh
   retro-mugen-packer select-cache ~/games/MyGame-packed
   ```

## 4. Fight in it

1. Start the game again, or reload the page in a browser.
2. Choose **Training** on the title menu, then choose two characters.
3. Press Right or Left until the stage's name is **Dojo**, then press an attack button, such as `,`
   on the keyboard.

Walk to both sides and jump. The camera follows you, and the picture always fills the screen.

## 5. Change the floor

Players stand `zoffset` units below the top of the view. In `dojo.def`, change it from `200` to
`180` and start the fight again. The fighters now stand farther back on the wooden floor. Then set
it to `200` again.

## If something looks wrong

| What you see | What to check |
|---|---|
| The stage isn't in the list | The line in `[ExtraStages]` and the names of the files, including uppercase and lowercase letters. |
| The fight doesn't start | `dojo.sff` must be beside `dojo.def`. |
| The fighters float or sink | `zoffset`. |
| The picture isn't centred | The axis of the sprite, if you use your own picture. |
| An empty area appears at a side | The picture must cover everything the camera can show: 320 units, plus 150 on each side, is 620. |

## Make it your own

- **Use your own picture.** Make it at least 620 pixels wide and 262 high. Put it in an `.sff` file
  as sprite `0,0`, with a sprite editor such as Fighter Factory. Set the axis to the middle of its
  width and at least 22 pixels below its top. [Sprite files](../../reference/formats/sprites/) lists
  the kinds of `.sff` file that work.
- **Add music.** Put a file in `sound` and name it in the [`[Music]`
  section](../../reference/stages/#music-music) of the stage.
- **Add depth or movement.** [Backgrounds](../../reference/formats/backgrounds/) shows how to add
  layers that move at different speeds.
- **Change the camera.** [Stage camera](../../reference/stages/camera/) explains when it follows a
  player and when it zooms.
