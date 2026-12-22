---
title: Online play
description: How online play works, for players.
---

Two players fight each other over the internet, each on their own machine. This page says where
online play works, how a game turns it on, how two players meet, and what happens when the
connection is poor or drops.

## How it works

Each player's machine runs the whole fight. Only the buttons each player presses travel between
the two machines. Both games feed the same buttons into the same fight, so both show the same
fight.

A small **online service** (also called the lobby) introduces the two players and helps their
games find a path to each other. Once the games are connected, the service is out of the way: it
never sees a button.

## Where it works

| Host | Online play |
|---|---|
| Desktop (Linux, Windows, macOS) | Yes |
| Web | Yes, in a browser with WebRTC and Web Workers |
| Android | 7.0 and later. There is no app to install yet, so this is for developers for now. |
| Libretro | No. A frontend can pause, rewind or fast-forward a core, and a connection to another player can't follow that. |

## Turning it on

A game offers online play when it names an online service. Then the title shows an **Online**
item; without one, the item is hidden.

The game folder names its service in `data/mugen.cfg`:

```ini
[Online]
Service = wss://example.org
```

The host can name one in its place, and the host's wins:

- **Desktop:** the `RETRO_MUGEN_ONLINE_SERVICE` environment variable.

  ```sh
  RETRO_MUGEN_ONLINE_SERVICE=wss://example.org cargo run -p retro-mugen --features native --release -- --content ~/games/MyGame-packed
  ```

- **Web:** the page's `online` query parameter, as in `http://localhost:3000/?online=wss://example.org`.

An `https://` address works too: the game takes it as the same host's `wss://`. The program must
also know which version of retro-mugen it is. A build from a git clone or from GitHub's source
archive does; without it, the title offers no online play.

More on the key in [`mugen.cfg`](../../reference/engine/mugen-cfg/) and
[Command line and environment](../../reference/engine/command-line-and-environment/). To run your
own service, see [Hosting a lobby](../../reference/online/hosting-a-lobby/).

[Source](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen-game/src/game.rs#L440-L452),
[the host's service](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen/src/online_carrier.rs#L118-L140)

## Playing a match

1. Choose **Online** on the title. The game gets ready first ("Getting the game ready for online
   play…"): it works out what it will compare with the other player.
2. The first time, read the notice and choose **Accept**. Playing online connects you directly to
   your opponent, so each of you can see the other's public IP address. The game remembers that
   you accepted.
3. Pick a way to meet:
   - **Quick match** pairs you with someone else who is waiting. It looks on your continent first;
     after 20 seconds, both of you accept anyone.
   - **Create room** gives you a six-digit code, such as `042137`. Send it to a friend and wait.
     Back cancels. A room lasts two hours.
   - **Join room** takes a friend's code. Up and down change a digit; left and right move between
     them.
4. Pick your character. Each player moves only their own cursor.
5. Fight.
6. After the match, choose **Rematch**, **Change characters** or **Leave**.

What differs between the two ways to meet:

| | Quick match | Room |
|---|---|---|
| Rules (life, round time, game speed) | The game's own, as `mugen.cfg` writes them. Options set in the game are ignored. | The room creator's, as set in their Options. |
| Stage | Drawn at random. | The room creator picks it. |

Online play is versus with one fighter on each side. Simul and Turns teams aren't offered.

If you're paired with a test bot, the fight says "Your opponent is a bot:" and its name for its
first three seconds.

## Same game, same version

Two players meet only when three things match:

- **The version of online play** their games speak.
- **The version of retro-mugen.** It names the release and the exact commit built, such as
  `0.1.0+3cd1ecb2`. Two different builds could play one fight differently.
- **The game data.** The game sums up, in one fingerprint called the **data digest**, the files
  that decide how a fight plays:
  - `select.def`, the list of characters and stages;
  - each character's `.def`, its constants, state files, common states, commands and animations
    (`.air`);
  - each stage's `.def`;
  - `fight.def` and its sparks' animations;
  - the settings of `mugen.cfg` a fight reads.

  Sprites, sounds, music, fonts and the motif's other screens aren't in it. So a different
  portrait doesn't matter, but one different character file does.

The easiest way to match is for one person to [pack the game](../run-your-game/) and share the
packed folder. The packer writes `data/online.manifest`, the digest worked out ahead of time, so
the game gets ready faster. If you change the packed game's files later, run
`retro-mugen-packer select-cache` on it to work out the manifest again.

When something differs:

- **Quick match** never pairs you with that player. You keep waiting for someone who matches.
- **Join room** is refused, and the game says what differs: "The other player has another version
  of retro-mugen." (with both versions), or "The other player's game data differs from yours."

Before the first round, both games check again that they loaded the same characters, stage, fight
screen and rules. If not, the match ends with "The two games didn't load the same match:" and what
differs.

[Source: the data digest](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen-game/src/online/entry_step.rs#L17-L90),
[the messages](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen-game/src/online/online_texts.rs#L77-L113)

## During the fight

### Input delay

A button you press plays two **ticks** later, on both machines. A tick is one step of the fight,
usually 60 a second, so two ticks are about 33 ms. That head start covers most of the time your
button takes to reach the other machine. The delay is fixed: no option changes it.

### Prediction and rollback

When the other player's buttons haven't arrived yet, your game doesn't wait. It guesses that they
still hold what they held last, which is usually right. When the real buttons arrive and differ,
your game goes back and plays those ticks again with them: a **rollback**. You may see the other
fighter jump a little.

Your game guesses at most 8 ticks ahead. Past that it stops for a tick and waits: a **stall**,
which feels like a stutter. Stalls come when the connection is slow or uneven.

### Leaving

Press Esc, or Back on Android, then choose **Leave** or **Keep playing**. The fight doesn't stop
while you choose, and your buttons don't reach your fighter. Pause does nothing in an online
fight: the other player's fight can't stop.

### When the other player goes quiet

- After 1 second with nothing from the other player, "Waiting for the opponent" shows over the
  fight. If they come back, the fight goes on.
- After 5 seconds, the match ends: "The connection to the other player was lost."
- If they chose Leave: "The other player left."

There is no reconnection: a match that ends this way is over. In a browser, a hidden tab stops the
game, which the other player sees as silence. Keep the tab in front.

### Out of sync

Twice a second or so, the two games compare a fingerprint of the fight. If the fights ever differ,
the match ends: "The two games no longer play the same fight. They parted at tick …". Fights are
checked to play the same on every host with the stock M.U.G.E.N content; other characters could
still part. The game writes a report of it to the host's log.

[Source: delay, window and timeouts](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay/src/rollback/session_settings.rs#L1-L31)

## Direct connections and relays

The two games connect **directly** when their networks allow it. That is the fastest path, and it
costs nothing. It is also why each player can see the other's public address.

Some pairs of networks can't reach each other directly. Then the games need a **relay**: a server
that passes the traffic between them. The online service hands one out if whoever runs it has set
one up. The games always try the direct path first and use the relay only when no direct path
works. A relay doesn't hide addresses.

Without a relay, such a pair gives up after 30 seconds: "No way to the other player's machine was
found."

Other messages before a match:

| Message | What it means |
|---|---|
| The online service can't be reached. | The address is wrong, or the service or your network is down. |
| The online service is busy. Try again later. | The service turned you away for now. |
| No room has that code. | Check the code. Rooms close after two hours. |
| That room already has two players. | Someone else joined first. |

[Source: relays](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay-transport/src/ice_configuration.rs#L18-L20),
[connection deadline](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay-transport/src/peer_watch.rs#L16)

## Statistics and logs

To see how the connection is doing, turn on **Online Statistics** in Options (it shows only in a
game that offers online play), then keep it with **Options File** (right saves). A line along the bottom of
every online fight then shows, refreshed twice a second:

```text
ping 12 ms (8) · 60 fps · ahead 0 · predicted 0.4 · rollback 3/s, deepest 2 · stalls 0 (2) · skips 0 (9)
```

| Part | Meaning |
|---|---|
| `ping 12 ms (8)` | The round trip to the other machine, and in brackets the shortest of the fight. |
| `60 fps` | Frames drawn a second. |
| `ahead 0` | How many ticks your game runs ahead of the other; behind when negative. |
| `predicted 0.4` | How many ticks, on average, ran on guessed buttons. |
| `rollback 3/s, deepest 2` | Rollbacks a second, and the most ticks one played again. |
| `stalls 0 (2)` | Stalls a second, and in the whole fight. |
| `skips 0 (9)` | Ticks a game left out to let the other catch up, a second and in the whole fight. A few at the start are normal. |

A good connection shows a small, steady ping, prediction around a tick or two, shallow rollbacks,
and few or no stalls.

The game also writes to the host's log: how the connection was made (`online play:` lines,
including whether it is direct or goes through a relay), a line of numbers every 5 seconds
(`online fight, last 5 s:`), and a summary at the end of the fight. On desktop the log is the
terminal; on the web, the browser's developer console. The log never holds an address.

[Source: the statistics line](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen-game/src/online/online_statistics_reading.rs#L105-L111)

## Not built yet

More than two players, team modes other than single fighters, spectators, reconnecting to a match,
accounts, sending game files between players, and saved replays.
