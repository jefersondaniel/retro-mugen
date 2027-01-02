---
title: Online test bot
description: retro-mugen-bot, a peer without a window that plays online matches, and how to run it.
---

`retro-mugen-bot` plays online matches without a game window. It reads a game from disk and meets an
opponent through a lobby. A computer player then watches the fight and presses the buttons, as a
person would. It is in
[`crates/retro-mugen-bot`](https://github.com/jefersondaniel/retro-mugen/tree/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen-bot).

Use it to:

- check that a lobby you host works, from joining a room to the end of a match;
- have an opponent when you test online play alone;
- try a match over a slower network than the one you are on.

It takes the same steps as the game's own online play, without the screens: the lobby, the greeting,
the rules, the picks, loading, the fight under rollback, the result, and what comes after. Its
opponent's game shows it as a bot.

## What it needs

- **The same game files as its opponent.** The bot is matched only with a peer whose game data
  digest is the same, as any player is. See [Which players can meet](../#which-players-can-meet).
- **The same build as its opponent.** Build it from the same commit as the opponent's game. The
  build must know its commit: build it from a git checkout of the repository, or from an archive
  `git archive` made. Otherwise it can't play online and says so.
- **A lobby.** Your own, or one on your machine, as [Host a lobby](../lobby/) says.

## Running it

```text
cargo run -p retro-mugen-bot --release -- --game <folder> --service <wss://…> (--create | --join <code> | --queue)
        [--level <1..8>] [--character <roster index>] [--matches <n>] [--name <text>]
        [--round-time <counts>] [--life <percent>] [--extra-latency <milliseconds>]
```

Build it with `--release`: a debug build may not keep a fight's pace on a slow machine.

| Option | What it does | Default |
|---|---|---|
| `--game <folder>` | The game's folder, the one holding `data/`, `chars/` and `stages/`. Required. | — |
| `--service <address>` | The lobby's address: `wss://example.org`, or `ws://127.0.0.1:8787` for one on this machine. Required. | — |
| `--create` | Makes a room, prints its code, and waits for someone to join. | — |
| `--join <code>` | Joins the room with that six-digit code. | — |
| `--queue` | Waits in the queue for anyone with the same game. | — |
| `--level <1..8>` | How well the computer player plays. | 4 |
| `--character <index>` | The character to pick, by its place in `select.def`'s roster, counting from 0. | The game's first character |
| `--matches <n>` | How many matches to play with the same opponent, rematch after rematch, before leaving. At least 1. | 1 |
| `--name <text>` | The name the opponent sees. | `retro-mugen-bot` |
| `--round-time <counts>` | `[Options] Time` for the matches of a room this bot creates. Refused with `--queue`. | The game's |
| `--life <percent>` | `[Options] Life` for the matches of a room this bot creates. Refused with `--queue`. | The game's |
| `--extra-latency <milliseconds>` | Holds each of the fight's datagrams back this long before it goes, to try a slower network. | 0 |

Give exactly one of `--create`, `--join` and `--queue`.

**Who sets the rules.** Seat 0 sets the rules: the bot that made the room, or the one that waited
longer in the queue. It sends the game's own rules from `mugen.cfg`, with `--round-time` and
`--life` over them in a room it created. Seat 1 plays the rules it is sent, so with `--join` those
two options have no effect. A queue match is always played with the game's own rules, which is what
the queue promises whoever it pairs the bot with, so the two options are refused with `--queue`. In
a room, seat 0 also picks the stage, drawn among those offered; in the queue the stage is drawn from
the match's seed.

## An example

Start a lobby on your machine, from `crates/lobby-service`:

```sh
npx wrangler@4.164.0 dev --ip 127.0.0.1 --port 8787 --var QUEUE_TEST_CONTINENTS:allowed
```

Then, from the repository's root, one bot makes a room:

```sh
cargo run -p retro-mugen-bot --release -- --game /path/to/mugen \
  --service ws://127.0.0.1:8787 --create --name Host
```

It prints the room's code, such as `room code: 042137`. A second bot, or a game, joins with it:

```sh
cargo run -p retro-mugen-bot --release -- --game /path/to/mugen \
  --service ws://127.0.0.1:8787 --join 042137
```

To play against the bot from a game instead, start the game with
`RETRO_MUGEN_ONLINE_SERVICE=ws://127.0.0.1:8787`, and choose **Quick match** while a bot runs with
`--queue`. Two players on one machine share a continent, so they meet at once.

## What it prints

One line for each thing that happens, after the seconds since the bot started: being seated, the
room's code, connecting, the opponent's name and kind, the rules, the picks, loading, the start,
each side's result and why the match ended.

```text
[    0.412] seated 87 ms after asking: room 042137, seat 0, a room, no relay
[    0.412] room code: 042137
```

The transport's connection log is printed among them, its lines starting `online play:` and its
warnings marked `warning:`. During a fight, a line every 5 seconds says what the connection and
rollback cost, and a summary follows the fight. How to read both is in the `netplay` README:
[Reading the
numbers](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay/README.md#reading-the-numbers)
and [Reading the connection
log](https://github.com/jefersondaniel/retro-mugen/blob/871980ac7a83474e86b8a0baad61e57e8df482f0/crates/netplay/online-play.md#reading-the-connection-log).
A match that goes out of sync prints the report the game would save.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Every match it began was played to a result both sides gave alike. |
| 1 | Something ended it before that: the game couldn't be read, the lobby refused, the connection failed, the opponent left, or a match went out of sync. |
| 2 | The command line can't be read. The bot prints what is wrong and its usage. |

**Source:** [`bot_options.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen-bot/src/bot_options.rs#L9-L165),
[`delayed_datagrams.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen-bot/src/delayed_datagrams.rs#L1-L10),
[`bot_log.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen-bot/src/bot_log.rs#L1-L32),
[`online_bot.rs`, lines 278–316](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen-bot/src/online_bot.rs#L278-L316),
[`fight_report.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen-bot/src/fight_report.rs#L1-L10),
[`main.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen-bot/src/main.rs#L36-L47),
[`online_bot.rs`, lines 903–926](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen-bot/src/online_bot.rs#L903-L926)
