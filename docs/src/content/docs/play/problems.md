---
title: If something goes wrong
description: Find out why a M.U.G.E.N game doesn't start in retro-mugen, or why a character, sound or picture is missing, and check a download.
---

Find what you see, then follow the link or the advice. The guide for each device has its own problems too:
[Windows](../windows/#if-it-doesnt-work), [macOS](../macos/#if-it-doesnt-work),
[Linux](../linux/#if-it-doesnt-work),
[PlayStation Vita](../vita/#if-it-doesnt-work) and [RetroArch](../retroarch-settings/#if-the-game-doesnt-start).

| What you see | What to do |
|---|---|
| The game doesn't start, or closes at once | retro-mugen must know where the game is: the folder that contains `data`, with `mugen.cfg` in it. Then read [the messages](#read-the-messages). |
| A character, stage, sound or picture is missing | [Read the messages](#read-the-messages) to find the file's name. [Pack the game](../pack/) if the file is there but written with other uppercase or lowercase letters. |
| The select screen has no characters | `select.def` is missing or names none, or the game couldn't read the characters it names. [Read the messages](#read-the-messages) to find out. |
| The buttons do nothing, or do something else | See [Controls](../controls/). |
| **Online** isn't on the title menu | Check that [your platform has online play](../compatibility/#where-it-runs). If it does, see [If Online is missing](../online/#if-online-is-missing). |
| Something looks different from M.U.G.E.N 1.1 | See [Supported games and platforms](../compatibility/#how-close-it-is-to-mugen-11). |

If a game works in M.U.G.E.N 1.1 but not here, [open an
issue](https://github.com/jefersondaniel/retro-mugen/issues). Say which game and device you use, what
happens, and what the messages say.

## Read the messages

If retro-mugen can't find a file, it usually continues without it and writes a **warning**. The warning
names every place where it looked. In this example, the logo storyboard has no sound file:

```text
[WARN retro_mugen::events] the sound file of data/logo.def is missing, so it is left out; looked for data/logo.snd, logo.snd
```

Warnings never appear on the game's screen. Look for them here:

| Platform | Where to find warnings |
|---|---|
| Windows, macOS and Linux | The terminal you started the game from. [Windows](../windows/#read-the-error-message) and [macOS](../macos/#read-the-error-message) show how to open one. |
| Web | The browser's developer console. In most browsers, press F12. |
| RetroArch | RetroArch's log. Turn on **Settings > Logging > Logging Verbosity** first. |
| Android app | The system log, for developers: `adb logcat -s engine`. |
| PlayStation Vita | The console doesn't show them. Look for missing files in [the packer's report](../pack/#what-the-packer-reports). |

The game can't go on without some files, such as a screenpack. If the one that `mugen.cfg` names is missing, the
game uses `data/system.def`. If that is missing too, it stops and writes the error in the same place. RetroArch
and the PlayStation Vita also show the error on the screen.

## Check a download

Every file of a release has an **attestation**: a signed record that GitHub built the file from this
repository. To check a file, install the [GitHub command line tool](https://cli.github.com) and run this
command with the file's name:

```sh
gh attestation verify retro-mugen-vX.Y.Z-windows-x86_64.zip --repo jefersondaniel/retro-mugen
```

[The release](https://github.com/jefersondaniel/retro-mugen/releases/latest) also has `SHA256SUMS.txt`, with
the checksum of every file.

**Source:** [missing-file
warnings](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/mugen-file-system/src/missing_file.rs#L43-L62),
[where the program logs
them](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen/src/events.rs#L99-L100)
