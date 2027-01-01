---
title: Controls
description: The keyboard, gamepad and RetroPad buttons for playing and for the menus, and how to change them.
---

These are the buttons to play and to use the menus when you start a game for the first time. The
keyboard column is for player 1. You can [change them](#changing-controls) in the game.

| | Keyboard (player 1's stock keys) | Gamepad (default layout) | Libretro RetroPad |
|---|---|---|---|
| Move | Arrow keys | D-pad or left stick | D-pad or left stick |
| A / B / C | `,` `.` `/` | South / East / right shoulder | B / A / R |
| X / Y / Z | `l` `;` `'` | West / North / left shoulder | Y / X / L |
| Start | Enter | Select (Back, View, Share) | Select |
| Pause | Pause | Start, or a remote's Menu | Start or R3 |
| Confirm, in menus | Enter, or any of the six keys above | South | B |
| Choose a character | Any of the six keys above, not Enter | South, West, North or a shoulder button | B, Y, X, L or R |
| Back, in menus | Esc | East, or Back on Android | A, or L3 |
| Leave a fight, when not online | Esc | Start, then East; or Back on Android | L3, or Start then A |
| Ask to leave an online fight | Esc | Hold Start for one second, or press Back on Android | No online play |
| Exit, on the title | Esc | Back, on Android | L3 |

South, East, West and North are the bottom, right, left and top buttons on the right side of a
gamepad. They are A, B, X and Y on an Xbox pad, and Cross, Circle, Square and Triangle on a
PlayStation pad. The RetroPad is the standard gamepad of libretro frontends such as RetroArch.

## Player 2

Player 2 uses a second gamepad, RetroPad port 2 or these keys:

| | Keyboard |
|---|---|
| Up / Down / Left / Right | `W` `S` `A` `D` |
| A / B / C | `F` `G` `H` |
| X / Y / Z | `R` `T` `Y` |
| Start | `U` |

If you start with one gamepad, it controls player 1. With two gamepads, the game assigns them in the
order of their controller slots, starting with player 1.

Each player keeps their gamepad while it stays connected. If player 1 unplugs theirs, player 2 keeps
playing with the same gamepad. The next gamepad you connect goes to the first player without one.

In RetroArch and other libretro frontends, the port number decides which player the gamepad
controls.

## Gamepads

The button layout follows Street Fighter II on the Super NES and leaves the triggers free.

- **In menus**, South confirms and East goes back. On the title screen, East does nothing, so you
  can't quit by accident.
- **On the character select screen**, East goes back. The other five attack buttons choose the
  character, each with its own palette.
- **In a fight**, East is the B button. Offline, press Start to pause, then East to leave. Only
  the gamepad that paused can leave.
- **In an online fight**, hold Start on player 1's gamepad for one second, whichever side you play.
  Release Start, then choose **Leave** or **Keep playing**. Esc on the keyboard or Back on Android
  opens the same question. The fight continues while you decide.
- **In Team Co-op and Survival Co-op**, player 1 leads, whoever chose the mode. Only player 1's
  gamepad can use East to go back from the select and versus screens or to answer the continue
  screen.

## Changing controls

1. Open **Options → Input Config**.
2. Choose **Key Config** for a keyboard or **Joystick Config** for a gamepad. Each player has a
   column.
3. Choose a button, then press the key or gamepad button you want for it. To change every button for
   one player in turn, choose **Config all** in that player's column.
4. Go back to **Options** and select **Options File**.
5. Press Right until **Save** appears, then confirm.

While the game asks for a button:

- Press Space to leave the button unused.
- Press Esc to stop. If you chose **Config all**, this also puts back the buttons you had before.
- If you press a key that another of your buttons uses, that other button becomes unused.
- In **Key Config**, East on a gamepad stops too, as Esc does, so you can leave without a keyboard.
- In **Joystick Config**, East is a button like the others. On a PlayStation Vita or an H133 device,
  **Config all** therefore asks for every button before it ends. To change only a few, choose each of them
  instead.
- A gamepad's Start is kept for pausing or leaving a fight, whatever you choose here. Give M.U.G.E.N's
  Start button another one, such as Select.

On a keyboard, F1 starts **Config all** for player 1 and F2 starts it for player 2. **Default**
restores a player's original buttons, and **Exit** goes back.

The game saves your controls with your other [options](../options/) on this device. Your `mugen.cfg`
file stays unchanged.

The title and options screens always accept the original keys and gamepad layout, so you can always
reach the options to correct a mistake.

In RetroArch and other libretro frontends, change the buttons in the frontend's menu.

### If a gamepad does nothing

Check the **Joystick** row in **Input Config**: it is the only setting that turns a gamepad off. A
connected gamepad works whatever `Joystick.type` says in `mugen.cfg`.

### Set the controls in mugen.cfg

If you make a game, you can choose its original controls in `data/mugen.cfg`. For keyboard keys, use
names or the old M.U.G.E.N numbers. For gamepad inputs, use names.

```ini
[P1 Keys]
Jump = ArrowUp
A = KeyL

[P1 Joystick]
Jump = LeftY-
A = South
C = RightShoulder
```

Player 2's sections are `[P2 Keys]` and `[P2 Joystick]`. See [Keyboard and gamepad
names](../../reference/game-files/input-names/) for every name.

## Android

- Two gamepads control players 1 and 2.
- A TV remote controls player 1 until a gamepad connects. Its center button is South, Back goes back
  and Menu pauses.

## PlayStation Vita

The console's own buttons are player 1's gamepad, and there is no player 2. Cross is South, Circle is East,
Square is West and Triangle is North. L and R are the shoulder buttons. Change them in **Joystick Config**. [Play on a
PlayStation Vita](../vita/#buttons) lists what each button does.

**Source:** [`key_config.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/mugen-screens/src/options/key_config.rs#L1-L15)
