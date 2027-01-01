<p align="center">
  <a href="https://jefersondaniel.com/retro-mugen/">
    <picture>
      <source media="(prefers-color-scheme: dark)"
   srcset="docs/src/assets/brand/readme-logo-dark.png">
      <img src="docs/src/assets/brand/readme-logo-light.png" alt="RetroMugen" width="480">
    </picture>
  </a>
</p>

<p align="center">
  retro-mugen plays fighting games made for M.U.G.E.N&nbsp;1.1 on your computer, and in RetroArch on
  handhelds and Android devices.
</p>

<h3 align="center">
  <a href="https://jefersondaniel.com/retro-mugen/demo/">Play the demo in your browser</a>
</h3>

<p align="center">
  <a href="https://jefersondaniel.com/retro-mugen/play/">Download</a> ·
  <a href="https://jefersondaniel.com/retro-mugen/edit/">Edit a game</a> ·
  <a href="https://jefersondaniel.com/retro-mugen/reference/">Reference</a>
</p>

---

- **Play solo** in Arcade or Survival. The computer learns each fighter's moves from the character
  files and learns your habits as you fight.
- **Play together** on one device. Face a friend in Versus or join forces in Team Co-op.
- **[Play online](https://jefersondaniel.com/retro-mugen/play/online/)** with a friend using a room
  code, or choose Quick match to find another player.

You need a M.U.G.E.N 1.1 game: a folder that contains `data/mugen.cfg`. retro-mugen runs the game,
but doesn't include one.

## Play on a computer

On Windows and macOS, [download retro-mugen](https://jefersondaniel.com/retro-mugen/play/#download),
copy the program into your game's folder, beside `data` and `chars`, and double-click it. On Linux,
you start it from a terminal.

| Computer | Download and steps |
|---|---|
| Windows | [Play on Windows](https://jefersondaniel.com/retro-mugen/play/windows/) |
| macOS | [Play on macOS](https://jefersondaniel.com/retro-mugen/play/macos/) |
| Linux | [Play on Linux](https://jefersondaniel.com/retro-mugen/play/linux/) |

## Play in RetroArch

RetroArch is a free app with one menu for many games and consoles. retro-mugen is a **core** for it:
a file that teaches RetroArch to run M.U.G.E.N games. It works on Android and on ARM Linux
handhelds.

1. **[Download the
   core](https://jefersondaniel.com/retro-mugen/play/retroarch/#1-download-the-core)** for your
   device.
2. **[Prepare your
   game](https://jefersondaniel.com/retro-mugen/play/retroarch/#2-prepare-your-game)** on a
   computer: make a copy with corrected file names, then add an empty `.rge` file to it, such as
   `MyGame.rge`.
3. **[Copy both to the
   device](https://jefersondaniel.com/retro-mugen/play/retroarch/#3-copy-the-core-and-the-game-and-play)**.
   In RetroArch, load the core, then open the `.rge` file.

**[Follow the RetroArch guide](https://jefersondaniel.com/retro-mugen/play/retroarch/)** for each
step on your device, and for what works in RetroArch.

A device with an Allwinner H133 chip, such as the SJGAM M22 Pro, has no RetroArch. [Use its own
program](https://jefersondaniel.com/retro-mugen/play/h133/).

## Play on a PlayStation Vita (experimental)

There is an app for the PlayStation Vita and PlayStation TV, tried only in an emulator so far. It isn't
in a release yet, but you can [build it from source](crates/retro-mugen-vita/) on a Linux computer.

## If something doesn't work

- [Find what you see](https://jefersondaniel.com/retro-mugen/play/problems/), such as a game that
  doesn't start or a missing character.
- [Check compatibility](https://jefersondaniel.com/retro-mugen/play/compatibility/) to see what each
  platform supports and where retro-mugen differs from M.U.G.E.N 1.1.
- [Look up or change the controls](https://jefersondaniel.com/retro-mugen/play/controls/) for your
  keyboard or gamepad.
- [Open an issue](https://github.com/jefersondaniel/retro-mugen/issues) if a game that works in
  M.U.G.E.N 1.1 doesn't work here. Say which game and device you use, and what happens.

## Change your game

**[Edit a game](https://jefersondaniel.com/retro-mugen/edit/)** to learn how its files fit together.
Start by [adding a character](https://jefersondaniel.com/retro-mugen/edit/add-a-character/) or
[making a stage from one picture](https://jefersondaniel.com/retro-mugen/edit/make-a-stage/).

**[Open the reference](https://jefersondaniel.com/retro-mugen/reference/)** to look up a file,
setting, state controller or trigger.

**[Publish a game](https://jefersondaniel.com/retro-mugen/host/publish-a-game/)** you made as a web
page or an Android app.

## Licence

retro-mugen uses the [MIT licence](LICENSE). The [bundled
fonts](crates/retro-mugen-engine-host/fonts/) keep their own licences. Parts of the game logic
follow Ikemen-GO. [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) contains its licence and those of
the libraries the programs use.

M.U.G.E.N is a trademark of Elecbyte. retro-mugen is an independent project.

## Contributing

To build retro-mugen, change its code or use parts of it in your own project, read
[CONTRIBUTING.md](CONTRIBUTING.md).
