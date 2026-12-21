# Illustrations

Pictures the program draws in its own messages, made for retro-mugen and under its licence:

| Picture | Shown in |
|---|---|
| `tap.png` | A finger tapping: the box saying a tap starts the sound and fullscreen in a phone's browser |
| `controller.png` | A controller: the box saying the game needs one on a phone or a tablet |

They are icons in one colour, white on a transparent background, as icons on the web are: the
program tints them with the colour of the box's text, so a picture and its words always share the
colour that stands out on the panel. Each PNG is drawn from the SVG of the same name, 512 by 512:

```sh
inkscape tap.svg --export-type=png --export-filename=tap.png -w 512 -h 512
inkscape controller.svg --export-type=png --export-filename=controller.png -w 512 -h 512
```

The program bundles the PNGs, not the SVGs, and scales them down once, when the box is made.
