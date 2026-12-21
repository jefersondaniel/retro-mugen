# retro-mugen-bot

A retro-mugen peer without a window.
It reads a game from disk, meets an opponent through the online service, and plays online matches
as a person would: a computer player (`mugen-ai`) watches the fight as it is on this machine and
holds the buttons. To every fight, its own included, its player is a person; the computer player is
outside the fight, is never rolled back, and what it sent is final.

It takes the same steps as the game's own online play, without the screens: the lobby, the
greeting, the rules, the picks, the agreement, loading and comparing what was loaded, the fight
under its rollback session, the result, and what comes after.

```
cargo run -p retro-mugen-bot --release -- --game <folder> --service <wss://…> (--create | --join <code> | --queue)
        [--level <1..8>] [--character <roster index>] [--matches <n>] [--name <text>]
        [--round-time <counts>] [--life <percent>] [--extra-latency <milliseconds>]
```

| Option | Meaning |
|---|---|
| `--game <folder>` | The game's folder, the one holding `data/`, `chars/` and `stages/`. |
| `--service <address>` | The service's base address: `wss://host`, or `ws://127.0.0.1:8787` for one on this machine. |
| `--create` | Makes a room and prints its code, then waits for someone to join it. |
| `--join <code>` | Joins the room with that six-digit code. |
| `--queue` | Waits in the queue for anyone with the same game. |
| `--level <1..8>` | How well the computer player plays; 4 when not given. |
| `--character <index>` | The place in the roster (`select.def`'s characters, from 0) of the character to pick; the first one the game has when not given. |
| `--matches <n>` | How many matches to play with the same opponent, rematch after rematch, before leaving; 1 when not given. |
| `--name <text>` | The name the opponent sees; `retro-mugen-bot` when not given. |
| `--round-time <counts>` | `[Options] Time` for the matches of a room this bot creates. Refused with `--queue`. |
| `--life <percent>` | `[Options] Life` for the matches of a room this bot creates. Refused with `--queue`. |
| `--extra-latency <milliseconds>` | Holds each of the fight's datagrams back this long before it goes: to try a match over a slower network than the one the bot is on, so that predictions are corrected. 0 when not given. |

The bot that sets the rules is seat 0: the one that made the room, or the one that waited longer in
the queue. It sends the game's own rules from `mugen.cfg`, with `--round-time` and `--life` over
them when given in a room it created; seat 1 adopts what it is sent. A queue match is always played
with the game's own rules, which is what the queue promises whoever it pairs the bot with, so the
two options are refused with `--queue`. In a room, seat 0 also picks the stage, drawn among
those offered; in the queue the stage is drawn from the match's seed.

The bot is matched only with a peer that has the same game data and the same build: it needs the
same game files as its opponent, as any player does. Its opponent's game shows it as a bot.

It prints one line for each thing that happens: being seated, the room code, connecting, the
opponent's name and kind, the picks, loading, the start, each side's result and why it ended. It
exits with 0 once every match it began was played to a result both sides gave alike, 1 when
something ended it before that, and 2 for a command line it can't read. An out-of-sync match
prints the report the game would save.

It answers the game's file requests from disk with the case of each path exact, as every host does,
and works out move catalogs and rehearsals on its own thread, a little at a time, so the
connection is carried throughout. A debug build may not keep a fight's pace on a slow machine;
build it with `--release` there.
