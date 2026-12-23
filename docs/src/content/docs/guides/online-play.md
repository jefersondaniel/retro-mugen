---
title: Play online
description: Play a one-on-one match over the internet, enable online play for your own game, and find out what to do when a match doesn't connect or stops.
---

You can play a one-on-one match over the internet, with a friend or with someone who is waiting.

Open [the demo](../../play/), or start your own game. If the title menu shows **Online**, go
straight to [Play a match](#play-a-match). If it doesn't, see [If Online is
missing](#if-online-is-missing).

## What both players need

In the demo, everyone already has the same game, version and online service. To play your own game,
both players need:

- **The same game data.** The easiest way is for one person to [pack the
  game](../run-your-game/#1-pack-the-game) and share the packed folder.
- **The same version of retro-mugen**, built from the same commit.
- **The same online service**, also called a lobby.
- **A platform with online play:**

| Platform | Online play |
|---|---|
| Desktop (Linux, Windows, macOS) | Yes |
| Web browser | Yes, if it supports WebRTC and Web Workers |
| Android | Android 7.0 and later. There is no app to install yet, so only developers can use it. |
| RetroArch and other libretro frontends | No. A frontend can pause, rewind or speed up the game, and an online match can't follow that. |

## Play a match

1. Choose **Online** on the title menu. The game prepares its files first and shows "Getting the
   game ready for online play…".
2. The first time, read the notice and choose **Accept**. **Each player can see the other's public
   IP address**, even when the match goes through a [relay](#direct-connections-and-relays). The
   game remembers that you accepted.
3. Choose how to find an opponent: [a quick match](#quick-match) or [a
   room](#create-or-join-a-room).
4. Choose your character. Each player moves only their own cursor.
5. Fight.

If your opponent is a test bot, the fight shows "Your opponent is a bot:" and its name for the first
three seconds.

### Quick match

**Quick match** pairs you with someone else who is waiting. It looks for a player on your continent
first. After two players have each waited 20 seconds, it can pair them from anywhere. Until someone
is available, you keep waiting.

The game chooses the stage at random. It uses the life, round time and game speed from `mugen.cfg`,
and ignores what you changed in Options.

### Create or join a room

Use a room to play with a friend.

- **Create room** shows a six-digit code, such as `042137`. Send it to your friend and wait. Press
  Back to cancel. A room closes after two hours.
- **Join room** asks for your friend's code. Press Up or Down to change a digit, and Left or Right
  to move to another digit.

The player who created the room chooses the stage. The match uses the life, round time and game
speed from that player's Options.

### After the match

Choose **Rematch**, **Change characters** or **Leave**.

To leave during a fight, press Esc, or Back on Android, and choose **Leave**. The fight continues
while you decide, and your character doesn't respond to your buttons. Pause does nothing in an
online fight, because your opponent's game can't stop.

## If Online is missing

The title menu shows **Online** only when the game knows the address of an **online service**, also
called a lobby. The service introduces the two players to each other.

### Enable online play for your game

Write the service's address in the game's `data/mugen.cfg`, then restart the game:

```ini
[Online]
Service = wss://example.org
```

`wss://example.org` is an example. To run a service of your own, see [Hosting a
lobby](../../reference/online/hosting-a-lobby/).

You can also give the address when you start the game. The game then uses it instead of the one in
`mugen.cfg`.

- **Desktop:** set the `RETRO_MUGEN_ONLINE_SERVICE` environment variable.

  ```sh
  RETRO_MUGEN_ONLINE_SERVICE=wss://example.org cargo run -p retro-mugen --features native --release -- --content ~/games/MyGame-packed
  ```

- **Web:** add the `online` parameter to the page's address, as in
  `http://localhost:3000/?online=wss://example.org`.

If the address starts with `https://`, the game uses the `wss://` address of the same server.

If **Online** is still missing, check these two things:

- **How you built retro-mugen.** The program must know its own version. It does when you build it
  from a git clone or from GitHub's source archive.
- **The screenpack.** If `menu.itemname.online` in [`[Title Info]`](../../reference/screens/title/)
  is blank, the menu hides the item.

See [`mugen.cfg`](../../reference/engine/mugen-cfg/#online) and [Command line and environment
variables](../../reference/engine/command-line-and-environment/) for the details of these settings.

[Source](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen-game/src/game.rs#L440-L452),
[the host's
service](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen/src/online_carrier.rs#L118-L140)

## If you cannot connect

Find the message the game shows:

| Message | What it means | What to do |
|---|---|---|
| The online service can't be reached. | The address is wrong, or the service or your network is down. | Check your connection and the address. |
| The online service is busy. Try again later. | The service refused the request for now. | Wait, then try again. |
| No room has that code. | The code is wrong, or the room has closed. | Check all six digits, including a zero at the start. Check that both games use the same online service. If the room has closed, create another one. |
| That room already has two players. | Someone else joined first. | Create another room. |
| The other player has another version of retro-mugen. | You use different builds. The message shows both versions. | Build retro-mugen from the same commit. |
| The other player's game data differs from yours. | Your game files are different. | [Share one packed folder](#matching-game-files-and-versions). |
| The two games didn't load the same match: | The characters, stage, fight screen or rules differ. The message says which. | Share one packed folder. |
| No way to the other player's machine was found. | Your two networks can't connect directly, and no [relay](#direct-connections-and-relays) was available. The game stops trying after 30 seconds. | Try another network. |

**Quick match** never shows that versions or files differ. It only pairs you with a player whose
game matches yours, so you keep waiting until there is one.

## If the match stops or feels delayed

| What you see | Why |
|---|---|
| "Waiting for the opponent" | Nothing has arrived from the other player for 1 second. The fight continues if they come back. |
| "The connection to the other player was lost." | Nothing arrived for 5 seconds, so the match ended. You can't reconnect to it. |
| "The other player left." | The other player chose **Leave**. |
| "The two games no longer play the same fight. They parted at tick …" | The two fights became different, so the match ended. See [Out of sync](#out-of-sync). |
| Your opponent jumps a short distance | The game corrected a wrong guess about your opponent's buttons. See [Input delay and rollback](#input-delay-and-rollback). |
| The fight stutters | The connection is slow or uneven, and your game is waiting for your opponent's buttons. |

In a browser, keep the game's tab in front. A hidden tab stops the game, and after 5 seconds the
match ends.

## How online play works

Each player's device runs the whole fight. The two devices send each other only the buttons the
players press. Both games use the same buttons in the same fight, so both players see the same
fight.

The online service only helps the two games find each other. After they connect, it takes no part in
the match and never receives your buttons.

### Matching game files and versions

Two players can meet only when these three things match:

- **The version of online play** that their games use.
- **The version of retro-mugen**, which includes the exact commit, such as `0.1.0+3cd1ecb2`. Two
  builds could play the same fight differently.
- **The game data.** The game combines the files that affect a fight into one fingerprint, called
  the **data digest**, and compares it:
  - `select.def`, the list of characters and stages;
  - each character's `.def`, constants, state files, common states, commands and animations
    (`.air`);
  - each stage's `.def`;
  - `fight.def` and the animations of its sparks;
  - the settings in `mugen.cfg` that affect a fight.

Sprites, sounds, music, fonts and the screenpack's other screens can differ. For example, a
different portrait doesn't matter, but one different character file does.

The packer calculates the digest in advance and writes it to `data/online.manifest`, so a packed
game prepares for online play faster. If you change the packed files, [update the packed
game](../run-your-game/#after-editing-a-packed-game).

Before the first round, both games check again that they loaded the same characters, stage, fight
screen and rules.

[Source: the data
digest](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen-game/src/online/entry_step.rs#L17-L90),
[the
messages](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen-game/src/online/online_texts.rs#L77-L113)

### Input delay and rollback

A **tick** is one step of the fight. There are usually 60 ticks a second.

- **Input delay.** Each button works two ticks after you press it, about 33 ms, on both devices.
  This gives the button time to reach your opponent. The delay is fixed.
- **Prediction.** If your opponent's buttons haven't arrived yet, your game continues and assumes
  that they are still holding the same buttons. This guess is usually right.
- **Rollback.** If the guess was wrong, your game goes back and plays those ticks again with the
  real buttons. You may see your opponent jump a short distance.
- **Stall.** Your game predicts at most 8 ticks. After that, it stops for a tick and waits, which
  looks like a stutter. Stalls happen when the connection is slow or uneven.

[Source: delay, window and
timeouts](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay/src/rollback/session_settings.rs#L1-L31)

### Direct connections and relays

The two games connect **directly** when their networks allow it. A direct connection is the fastest,
and it is the reason each player can see the other's public IP address.

Some networks can't connect directly. The games then need a **relay**, which is a server that passes
the data between them. The online service provides one only if the person who runs it has set one
up.

The games always try a direct connection first and use a relay only when that fails. A relay does
not hide IP addresses.

[Source:
relays](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay-transport/src/ice_configuration.rs#L18-L20),
[connection
deadline](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay-transport/src/peer_watch.rs#L16)

### Out of sync

About twice a second, the two games compare a fingerprint of the fight. If the fights differ, the
match ends, and the game writes a report to its log.

Fights with the stock M.U.G.E.N content are tested to play the same on every platform. Other
characters could still cause a difference.

## Connection statistics and logs

To see the quality of the connection during a fight:

1. Open **Options** and turn on **Online Statistics**. This option appears only in a game with
   online play enabled.
2. To keep it on, select **Options File**, press Right until **Save** appears, then confirm.

A line at the bottom of every online fight then shows these numbers, updated twice a second:

```text
ping 12 ms (8) · 60 fps · ahead 0 · predicted 0.4 · rollback 3/s, deepest 2 · stalls 0 (2) · skips 0 (9)
```

| Part | Meaning |
|---|---|
| `ping 12 ms (8)` | The round trip to the other machine, and in brackets the shortest of the fight. |
| `60 fps` | Frames drawn a second. |
| `ahead 0` | How many ticks your game runs ahead of the other; behind when negative. |
| `predicted 0.4` | How many ticks, on average, ran on guessed buttons. |
| `rollback 3/s, deepest 2` | The game rolled back 3 times a second. The longest rollback played 2 ticks again. |
| `stalls 0 (2)` | No stalls in the last second, and 2 since the fight started. |
| `skips 0 (9)` | No skipped ticks in the last second, and 9 since the fight started. The game skips a tick to let the other game catch up. A few at the start are normal. |

A good connection has a low, steady ping, about one or two predicted ticks, short rollbacks, and few
or no stalls.

The game also writes to its log, which is the terminal on desktop and the developer console in a
browser:

- how the two games connected, directly or through a relay, in lines that start with `online play:`;
- the numbers above every 5 seconds, in lines that start with `online fight, last 5 s:`;
- a summary at the end of the fight.

The log never contains an IP address.

[Source: the statistics
line](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen-game/src/online/online_statistics_reading.rs#L105-L111)

## Current limits

Online play supports two players with one fighter each. These features are not available yet:

- more than two players, or Simul and Turns teams;
- spectators;
- reconnecting to a match;
- accounts;
- sending game files to the other player;
- saved replays.
