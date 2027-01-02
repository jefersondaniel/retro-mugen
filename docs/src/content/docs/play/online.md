---
title: Play online
description: Play a one-on-one match over the internet, enable online play for your own game, and find out what to do when a match doesn't connect or stops.
---

**To play a friend,** the easiest way is for both of you to open [the demo](../../demo/) and choose
**Online**. One of you creates a room and sends the other its code. Follow [Play a
match](#play-a-match).

**To play anyone who is waiting,** open the demo and choose **Quick match**.

You can also play your own game online. First check [what both players
need](#what-both-players-need). If the title menu has no **Online** item, see [If Online is
missing](#if-online-is-missing).

If something goes wrong, see [If you cannot connect](#if-you-cannot-connect) or [If the match stops
or feels delayed](#if-the-match-stops-or-feels-delayed).

## What both players need

In the demo, everyone already has the same game, version and online service. To play your own game,
both players need:

- **The same game data.** The easiest way is for one person to [pack the game](../pack/)
  and share the packed folder.
- **The same version of retro-mugen**: a [download](../#download) of the same release, or
  builds of the same commit.
- **The same online service**, also called a **lobby**. It helps two players find each other and
  connect.
- **A platform with online play:**

| Platform | Online play |
|---|---|
| Desktop (Linux, Windows, macOS) | Yes |
| Web browser | Yes, if it supports WebRTC and Web Workers |
| Android | Android 7.0 and later, in [an app you make](../../host/publish-a-game/#make-an-android-app) from a game that names a service. The demo app you can download doesn't name one. |
| RetroArch and other libretro frontends | No. A frontend can pause, rewind or speed up the game, and an online match can't follow that. |
| PlayStation Vita (experimental) | Yes, but [nobody has tried it on a real console](../vita/#what-works) |
| Devices with an Allwinner H133 | No |

## Play a match

1. Choose **Online** on the title menu. The game prepares its files first and shows "Getting the
   game ready for online play…".
2. The first time, read the notice and choose **Accept**. **Each player can see the other's public
   IP address.** See [Privacy](#privacy). The game remembers that you accepted.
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

### Leave during a fight

Hold Start on player 1's gamepad for one second, then release it. You can also press Esc on the
keyboard or Back on Android. The game asks "Leave the match?" with **Keep playing** selected.

On a gamepad, press Down to select **Leave**, then South to confirm. Press East to go back to
the fight. The fight continues while you decide, and your character doesn't respond to your
buttons. You can't pause an online fight because your opponent's game can't stop.

### After the match

Choose **Rematch**, **Change characters** or **Leave**.

## Privacy

Each player can see the other's public IP address. This is because the two games connect directly to
each other. Your opponent can still see it when the match goes through a
[relay](../../host/#direct-connections-and-relays), a server that passes the data between you.

The online service never receives your buttons, and the game's log never contains an IP address.

## If Online is missing

First check that [your platform has online play](../compatibility/#where-it-runs). There, the title menu shows
**Online** only when the game knows the address of an online service.

### Enable online play for your game

Write the service's address in the game's `data/mugen.cfg`, then restart the game:

```ini
[Online]
Service = wss://example.org
```

`wss://example.org` is an example. To run a service of your own, see [Host a
lobby](../../host/lobby/).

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
- **The screenpack.** If `menu.itemname.online` in
  [`[Title Info]`](../../reference/screenpacks/title-screen/) is blank, the menu hides the item.

See [`mugen.cfg`](../../reference/game-files/mugen-cfg/#online) and [Starting the
engine](../../reference/tools/starting-the-engine/#online-service) for the details of these
settings.

## If you cannot connect

Find the message the game shows:

| Message | What it means | What to do |
|---|---|---|
| The online service can't be reached. | The address is wrong, or the service or your network is down. | Check your connection and the address. |
| The online service can't be reached. Check this device's date and time. | The clock of your device is wrong, so it can't check that the service is the right one. | Set the date and the time, then try again. |
| The online service is busy. Try again later. | The service refused the request for now. | Wait, then try again. |
| No room has that code. | The code is wrong, or the room has closed. | Check all six digits, including a zero at the start. Check that both games use the same online service. If the room has closed, create another one. |
| That room already has two players. | Someone else joined first. | Create another room. |
| The other player has another version of retro-mugen. | You use different builds. The message shows both versions. | Build retro-mugen from the same commit. |
| The other player's game data differs from yours. | Your game files are different. See [Which players can meet](../../host/#which-players-can-meet). | Share one packed folder. If you changed its files, [update it](../../reference/tools/packer/#update-a-packed-game). |
| The two games didn't load the same match: | The characters, stage, fight screen or rules differ. The message says which. | Share one packed folder. If you changed its files, [update it](../../reference/tools/packer/#update-a-packed-game). |
| No way to the other player's machine was found. | Your two networks can't connect directly, and no [relay](../../host/#direct-connections-and-relays) was available. The game stops trying after 30 seconds. If it stops sooner, the other player left or lost the online service. | If it took 30 seconds, try another network. If not, try again with a new room. |
| The online service closed the connection. | Your game lost the service before the two of you were connected. | Try again. If you were in a room, create a new one and share its code. |

**Quick match** never shows that versions or files differ. It only pairs you with a player whose
game matches yours, so you keep waiting until there is one.

## If the match stops or feels delayed

| What you see | Why |
|---|---|
| "Waiting for the opponent" | Nothing has arrived from the other player for 1 second. The fight continues if they come back. |
| "The connection to the other player was lost." | Nothing arrived for 5 seconds, so the match ended. You can't reconnect to it. This also happens when a player who plays in a browser opens another tab: the browser stops the game while its tab is hidden. |
| "The other player left." | The other player chose **Leave**. |
| "The two games no longer play the same fight. They parted at tick …" | The two fights became different, so the match ended. See [When the two fights differ](../../host/#when-the-two-fights-differ). |
| Your opponent jumps a short distance | The game corrected a wrong guess about your opponent's buttons. See [Input delay and rollback](../../host/#input-delay-and-rollback). |
| The fight stutters | The connection is slow or uneven, and your game is waiting for your opponent's buttons. |

In a browser, keep the game's tab in front. A hidden tab stops the game, and after 5 seconds the
match ends.

To see the quality of the connection during a fight, open **Options** and turn on **Online
Statistics**. A line at the bottom of every online fight then shows the ping and other numbers. [How
to read the statistics](../../host/#how-to-read-the-statistics) explains each one. To keep the line
on, [save your options](../options/#save-your-settings).

## Current limits

Online play supports two players with one fighter each. These features are not available yet:

- more than two players, or Simul and Turns teams;
- spectators;
- reconnecting to a match;
- accounts;
- sending game files to the other player;
- saved replays.

[How online play works](../../host/) explains what happens during a match, for curious players and
developers.

**Source:** [when Online
appears](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen-game/src/game.rs#L440-L452),
[the platform's service
address](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen/src/online_carrier.rs#L118-L140),
[the
messages](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen-game/src/online/online_texts.rs#L77-L113)
