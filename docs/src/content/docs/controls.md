---
title: Controls
description: Keyboard, gamepad and RetroPad controls, and how to change them.
---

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

## Gamepads

- The layout follows Street Fighter II on the Super NES and leaves the triggers free.
- In menus, South confirms and East goes back, as on consoles.
- On the select screen, every button but East picks its own palette.
- East does nothing on the title, so a stray press can't quit.
- In a fight East is B, so leave with Start first, then East. Only the pad that paused can
  leave.
- Player 1 leads Team Co-op and Survival Co-op, whoever chose the mode: only player 1's pad
  goes back from the select and versus screens, or answers the continue screen, with East.

## Changing controls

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

## Android

- Two gamepads drive players 1 and 2.
- A TV remote drives player 1 until a pad connects. Its center button is South, Back goes back
  and Menu pauses.
