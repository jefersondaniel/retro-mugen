# retro-mugen-bot

`retro-mugen-bot` plays online matches from a terminal, with no game window.
Use it to check that a lobby you host works from the first connection to the result, or to have an opponent when you test online play alone.

You supply a game folder and the address of a **lobby**, the small service that pairs two players. The bot reads the game from disk, meets an opponent through the lobby, and lets a computer player press the buttons. It prints what happens and ends with an exit code.

## Run from the checkout

You need three things:

- **Rust and a git checkout of this repository.** The bot meets only a peer built from the same commit, and a build that doesn't know its commit can't play online. An archive made by `git archive` also works.
- **A game folder**, the one holding `data/`, `chars/` and `stages/`. Both players need the same game files. Paths must match the files' upper and lower case exactly, so prepare a game with [retro-mugen-packer](../retro-mugen-packer/) first. The commands below call the packed folder `game-packed`.
- **A running lobby.** [Start one on your machine](https://jefersondaniel.com/retro-mugen/host/lobby/#try-it-on-your-machine) from [lobby-service](../lobby-service/). It listens on port 8787.

Run the commands from the repository's root. Keep `--release`: a debug build may not keep a fight's pace on a slow machine.

## First example

Two bots can play each other on one machine. The first makes a room:

```sh
cargo run -p retro-mugen-bot --release -- --game game-packed \
  --service ws://127.0.0.1:8787 --create
```

It prints a line with a six-digit code, then waits for someone to join. Each line starts with the seconds since the bot started:

```text
[    0.412] room code: 042137
```

In a second terminal, join with the code you got:

```sh
cargo run -p retro-mugen-bot --release -- --game game-packed \
  --service ws://127.0.0.1:8787 --join 042137
```

Both bots print the connection, the opponent's name and kind, the picks, loading and the start of the fight. At the end, each prints both sides' results, then `done: 1 matches played`.

| Exit code | Meaning |
|---|---|
| 0 | Every match it began was played to a result both sides gave alike. |
| 1 | Something ended it before that. The last line says what. |
| 2 | The command line can't be read. The bot prints what is wrong and its usage. |

To play against the bot yourself, [point your game at the same lobby](https://jefersondaniel.com/retro-mugen/host/bot/#an-example). Your game shows the opponent as a bot.

## Options

Give `--game`, `--service`, and exactly one of `--create`, `--join` and `--queue`.

| Option | Meaning |
|---|---|
| `--game <folder>` | The game's folder, the one holding `data/`, `chars/` and `stages/`. |
| `--service <address>` | The lobby's base address: `wss://example.org`, or `ws://127.0.0.1:8787` for one on this machine. |
| `--create` | Makes a room and prints its code, then waits for someone to join it. |
| `--join <code>` | Joins the room with that six-digit code. |
| `--queue` | Waits in the queue for anyone with the same game and build. |
| `--level <1..8>` | How well the computer player plays; 4 when not given. |
| `--character <index>` | The character to pick, by its place in the roster (`select.def`'s characters, from 0); the first one the game has when not given. |
| `--matches <n>` | How many matches to play with the same opponent, rematch after rematch, before leaving; 1 when not given. |
| `--name <text>` | The name the opponent sees; `retro-mugen-bot` when not given. |
| `--round-time <counts>` | `[Options] Time` for the matches of a room this bot creates. Refused with `--queue`. |
| `--life <percent>` | `[Options] Life` for the matches of a room this bot creates. Refused with `--queue`. |
| `--extra-latency <milliseconds>` | Holds each of the fight's datagrams (network packets) back this long before it goes, to try a match over a slower network, so that predictions are corrected; 0 when not given. |

**Who sets the rules.** Seat 0 does: the bot that made the room, or the player who waited longer in the queue. A bot in seat 0 sends the rules in its game's `mugen.cfg`, with `--round-time` and `--life` over them in a room it created. Seat 1 adopts what it is sent, so those two options do nothing with `--join`. A queue match always uses the game's own rules, because the queue promises that to whoever it pairs.

**Who picks the stage.** In a room, a bot in seat 0 draws one of the stages the game offers. In the queue, the stage is drawn from the match's seed.

## How it plays

The bot takes the same steps as the game's own online play, without the screens: the lobby, the greeting, the rules, the picks, the agreement, loading, comparing what was loaded, the fight, the result, and what comes after.

The fight runs with **rollback**: each side predicts the other's buttons, then goes back and corrects the fight when a prediction was wrong. The computer player, from [mugen-ai](../mugen-ai/), stays outside that. It watches the fight as it is on this machine and holds buttons, as a person would. It is never rolled back, and what it sent is final. To every fight, its own included, the bot's player is a person.

With no game window, the bot does the host's work itself. It answers the game's file requests from disk. It also prepares what the computer player knows of each character: a catalog of its moves, and a rehearsal that tries them out. It does this a little at a time between network updates, on the same thread, so the connection is carried throughout.

If a match goes out of sync, meaning the two fights differ, the bot prints the report the game would save and exits with 1.

## Further reading

- Read how the options are parsed, or follow the match flow in the code. [Command line](src/bot_options.rs) · [Match flow](src/online_bot.rs)
- Read the operator's page, with the lobby command and more about the output. [Online test bot](https://jefersondaniel.com/retro-mugen/host/bot/)
- Understand the connection and rollback lines a fight prints. [Reading the numbers](../netplay/online-play.md#reading-the-numbers) · [Reading the connection log](../netplay/online-play.md#reading-the-connection-log)
- Learn how online play works, or find another part of the engine. [Online play](../netplay/online-play.md) · [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
