---
title: Online protocol
description: How the game and the lobby talk, how two peers connect through WebRTC, and what they say to each other during a match.
---

This page is an overview for contributors: who says what to whom, in which order, and why. It names
the messages and what they are for, not their bytes. For the same ideas in plain words, start with
[How online play works](../). The long explanation, rollback included, is the [`netplay`
README](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay/README.md).

A match goes through four stages:

1. **A seat.** The game asks the lobby for a seat over a WebSocket.
2. **Signalling.** The two games exchange WebRTC offers, answers and candidates through the room's
   signal socket.
3. **The connection.** The games connect over WebRTC and greet each other.
4. **The match.** They agree on the match, load it, and play the fight under rollback.

The game never waits on the network. It leaves requests on a **desk** (`TransportDesk`), and the
host brings back events once a frame, as it does for files. The host's side is `NetplayTransport`,
in `netplay-transport`, which works natively and in a browser.

## Versions and the match key

Two version numbers keep apart builds that would misread each other:

| Version | Value | Covers | Where it travels |
|---|---|---|---|
| `WIRE_PROTOCOL_VERSION` | 3 | Everything two peers say to each other: the match messages and the fight's datagrams. | In the match key, and as the first byte of every datagram. |
| `LOBBY_PROTOCOL_VERSION` | 3 | What the game and the lobby say: the sockets, their queries and the replies. | As `&lobby=3` on every seat request, and in `GET /v1/info`. |

A change an older build would misread raises the version. The lobby refuses a seat request that says
an older lobby version with `ProtocolDiffers`, a refusal every version reads.

Two players meet only when their **match key** is equal. It has three parts:

- **The protocol version**: `WIRE_PROTOCOL_VERSION`.
- **The engine version**: the release and the commit the game was built from, such as
  `0.1.0+3cd1ecb2`. Two builds of different commits may run a fight differently, which rollback
  cannot survive. A build that cannot name its commit is not offered online play.
- **The game data digest**: a SHA-256 over a manifest with one entry for each character, each stage,
  the roster, the fight screen and the rules. Each entry is a hash of the files a fight is parsed
  from. Sprites, sounds, fonts and the other screens are not in it. The game reads the manifest from
  `data/online.manifest` when the game folder ships one, or works it out from the files.

## 1. A seat

The game opens a WebSocket to the lobby, with its match key in the query:

| The player chooses | Socket | What comes back |
|---|---|---|
| Create room | `/v1/rooms/new` | `Seated`, seat 0, with the room's code to read to a friend. |
| Join room | `/v1/rooms/<code>/join` | `Seated`, seat 1, or `Refused`. |
| Quick match | `/v1/queue` | `Queued`, then `Seated` once someone is found. |

`Seated` carries the room's code, the seat, a token for the signal socket, the ICE servers (STUN,
and a relay when there is one) and whether it is a quick match. The socket must open within 10
seconds, and the first reply must come within 10 seconds of that. A queued player waits as long as
they like. Every route, reply and refusal is in [Lobby API](../lobby-api/).

## 2. Signalling

With its token, each game opens the room's signal socket, `/v1/rooms/<code>/signal`. The game's
WebRTC side is [`matchbox_socket`](https://github.com/johanhelsing/matchbox) 0.15, and the room
speaks matchbox's own signalling protocol:

1. The room gives each peer an id (`IdAssigned`).
2. When the second seat opens its socket, the seat already there is told (`NewPeer`). That game
   makes the WebRTC offer.
3. Offers, answers and network candidates go from one peer to the other as `Signal` messages. The
   room passes them on and reads nothing in them.
4. A seat whose socket closes is announced to the other as `PeerLeft`.

matchbox takes one ICE server entry. So the seat's STUN servers and its relay go into that one entry
together, with the relay's credentials, which STUN ignores. Only URLs a browser accepts go in. The
game sets no transport policy: WebRTC prefers a direct path, and the relay carries the match only
when no direct path works.

## 3. The connection

The WebRTC connection between the two peers has two **lanes**:

| Lane | Channel | For |
|---|---|---|
| Reliable, ordered | 0 | The match messages, and the transport's greeting. |
| Unreliable, unordered | 1 | The fight's datagrams, which carry buttons. |

When matchbox says the peer is connected, the transport doesn't believe it yet: on native, the first
message can be lost while the data channels open. So the two transports **greet** each other first.
Each sends "ready" on the reliable lane, again every 100 ms, and acknowledges each "ready" it gets.
A side that has the other's "ready" and an acknowledgement of its own is connected, and only then is
the game told (`PeerConnected`). Every reliable packet starts with a byte that says whether it is
the game's message or the transport's own.

The whole handshake, signalling and greeting, has a deadline of 30 seconds
(`PEER_CONNECT_DEADLINE_MILLISECONDS`) from the moment the other peer is known to be there. matchbox
has none of its own. Past it, the game gives up: no way to the other player was found.

The transport logs each step of the handshake, every line starting `online play:`, with no address,
port or credential in it. How to read it is in the `netplay` README, [Reading the connection
log](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay/README.md#reading-the-connection-log).

### Known problem: a slow handshake in the browser

In a browser, matchbox 0.15 sends its offer and its answer only once the browser has finished
listing its network addresses. A STUN or TURN server that doesn't answer holds that list up for tens
of seconds, about 40 in Chrome. That is past the 30-second deadline, so the match never starts, even
when a direct path would work. Native games send their descriptions at once and are not held up. The
game logs a warning that names the likely cause. This is tracked in [issue
#4](https://github.com/jefersondaniel/retro-mugen/issues/4).

## 4. The match

### Messages

Once connected, the peers run the **match flow** on the reliable lane. Each message is encoded with
[postcard](https://docs.rs/postcard) and is at most 4096 bytes.

| Message | Sent by | What it is for |
|---|---|---|
| `Hello` | Both, first | The match key, whether a person or a bot plays, and the name to show. The keys are compared again. |
| `Rules` | Seat 0 | The settings the fight reads: life, round time, game speed and the others. A quick match uses the game's own. |
| `Cursor` | Both | This peer's cursor moved on the select screen. |
| `Pick` | Both | This peer's character pick. |
| `StageCursor`, `StagePick` | Seat 0, in a room only | The stage select. A quick match draws its stage from the match's seed. |
| `Agreed` | Seat 0 | The agreed match: both picks, the stage, a seed, the rules, and the input delay and prediction window. |
| `Loaded` | Both | Digests of what this peer loaded, and of the fight's starting state. |
| `Start` | Seat 0 | Both loaded the same: the fight begins. |
| `Result` | Both | How the match ended, once its last tick is settled. The two must be equal. |
| `After` | Both | What comes next: a rematch, new characters, or leaving. |
| `Leave` | Either | This peer is leaving. |
| `Refused` | Either | Why this peer ends the flow; it leaves after. |

`Hello` stays the first message, with the key first, in every version. A peer of another version can
always read it, and is told its key differs rather than that it speaks nonsense. Seat 0 owns
whatever has one owner: the rules, the stage, the description, the start, and the fight's
checkpoints. A message only seat 0 may send, coming from seat 1, ends the flow.

### Phases

Each phase that waits on the other peer has a timeout.

| Phase | What happens | Waits at most |
|---|---|---|
| Greeting | Both send `Hello`; the keys must be equal. | 10 s |
| Rules | Seat 0 sends the rules. | 10 s |
| Picking | The select screen, until seat 0 sends `Agreed`. | 3 min |
| Agreeing | After a rematch, seat 0 sends a new description. | 10 s |
| Loading | Each loads the match and sends `Loaded`. | 90 s |
| Ready | Both loaded the same; seat 0 sends `Start` once its versus screen ends. | 2 min |
| Fighting | The rollback session runs the fight. It watches the peer itself. | — |
| Result | This peer sent its result and waits for the other's. | 15 s |
| After | Each chooses a rematch (back to Agreeing), new characters (back to Picking), or leaving. | 1 min |

### The fight

Both games run the whole fight. Only buttons travel, in **datagrams** on the unreliable lane, one
each way per tick. The fight is deterministic: the same state and the same buttons give the same
next state on every machine.

- **Input delay.** A button read on one tick is played two ticks later on both machines. That gives
  the datagram a head start.
- **Prediction.** When the other player's buttons for a tick haven't arrived, the game doesn't wait.
  It predicts them as the last ones it knows, and runs on.
- **Correction.** When the real buttons differ from the prediction, the game goes back to the state
  it saved before the first wrong tick and runs every tick again. The game saves the state before
  every tick.
- **Stalls.** The game never runs more than eight ticks past the last tick it has both players'
  buttons for. Past that it waits: a stall.
- **Time sync.** A game that runs ahead of the other skips a tick now and then, so the two stay
  level without a shared clock.
- **A quiet peer.** After a second of silence the game shows that it is waiting for the opponent.
  After five, the match ends: the connection was lost.

A datagram carries this peer's buttons for every tick the other has not acknowledged (so a lost
datagram costs nothing), an acknowledgement of the other's, the tick the sender is on, a measure for
the time sync, the clocks for the round trip, a checkpoint, and the match's identifier. It is at
most 559 bytes.

## The three checks

Determinism is the whole bet, so three checks make sure the two games play the same fight:

1. **The match key, at pairing.** The lobby compares keys: a queue holds one key, and a room refuses
   a join whose key differs. The peers compare them again in `Hello`.
2. **What was loaded, before the fight.** Each peer hashes the files of this match again and digests
   the starting state, and sends them in `Loaded`. If they differ, the match is refused before it
   starts.
3. **The state, during the fight.** Seat 0 opens a **checkpoint**, a tick, at most every 30 ticks.
   Each peer digests the state at that tick once it is settled, and sends the digest in its
   datagrams. If they differ, the match ends on both sides as out of sync, and the game logs a
   report.

The results are compared too: two games that saw the match end differently say so.

## Not built

More than two peers, team modes other than single fighters, spectators, reconnection, accounts, and
sending game content between players. The game makes a replay record of a match, but no host keeps
it yet.

**Source:** [`netplay-transport/src/lib.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay-transport/src/lib.rs#L1-L40),
[`protocol_version.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay/src/protocol_version.rs#L1-L7),
[`lobby_reply.rs`, lines 11–22](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay-protocol/src/lobby_reply.rs#L11-L22),
[`match_key.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay-protocol/src/match_key.rs#L20-L29),
[`game_data_digest.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay-protocol/src/game_data_digest.rs#L19-L24),
[`game_manifest_loader.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen-game/src/online/game_manifest_loader.rs#L1-L15),
[`service_address.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay-transport/src/service_address.rs#L32-L63),
[`lobby_watch.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay-transport/src/lobby_watch.rs#L9-L11),
[`lobby_reply.rs`, lines 29–78](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay-protocol/src/lobby_reply.rs#L29-L78),
[`signalling.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/signalling.rs#L1-L28),
[`ice_configuration.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay-transport/src/ice_configuration.rs#L1-L20),
[`peer_connection.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay-transport/src/peer_connection.rs#L1-L24),
[`peer_watch.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay-transport/src/peer_watch.rs#L1-L20),
[`reliable_packet.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay-transport/src/reliable_packet.rs#L1-L13),
[`match_message.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay/src/match_flow/match_message.rs#L14-L101),
[`match_phase.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay/src/match_flow/match_phase.rs#L1-L75),
[`rollback_session.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay/src/rollback/rollback_session.rs),
[`session_settings.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay/src/rollback/session_settings.rs#L1-L31),
[`wire.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay/src/rollback/wire.rs#L39-L70),
[`checkpoint_exchange.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay/src/rollback/checkpoint_exchange.rs)
