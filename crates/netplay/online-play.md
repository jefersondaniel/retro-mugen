# How online play works

How retro-mugen's online play works, for someone new to the project and new to rollback. It is
the overview of every online crate, not only [`netplay`](README.md). Every setting below is a named constant, named so that it
can be found with a search.

## The idea

Two players each run the whole fight on their own machine. Only buttons travel between them,
never the state of the fight: each game feeds the same buttons, tick by tick, into the same
deterministic fight, so both arrive at the same state. A **tick** is one step of the fight,
usually 60 a second (see [Ticks and buttons](#ticks-and-buttons)). A small service introduces the
two players to each other and helps their games find a direct path; once they are connected it is out of the way and never sees a button.

```mermaid
flowchart LR
    A["Game A<br/>(desktop, phone or browser)"]
    B["Game B<br/>(or retro-mugen-bot)"]
    S[("Online service<br/>Cloudflare Worker")]
    A -- "WebSocket: room or queue,<br/>then signalling" --> S
    B -- "WebSocket: room or queue,<br/>then signalling" --> S
    A <-- "WebRTC, direct:<br/>messages and datagrams" --> B
```

Every participant is a **peer**: a person's game on any host, or `retro-mugen-bot`, a program that plays
without a window. The connection between two peers has two **lanes**: a reliable, ordered one
for the few messages that agree on a match, and an unreliable, unordered one for the
**datagrams** that carry buttons during the fight.

## The pieces

| Crate | What it is for |
|---|---|
| [`netplay-protocol`](../netplay-protocol/src/lib.rs) | What a game and the service share: the match key, the six-digit room code, the service's replies. |
| `netplay` (this crate) | The rollback session and its wire, the match flow two peers run on the reliable lane, and the transport desk. No I/O and no clock; a session allocates nothing per tick. |
| [`netplay-transport`](../netplay-transport/src/lib.rs) | Carries the desk to the network: the service's WebSockets and the WebRTC connection, native and in a browser. |
| [`retro-mugen-game`](../retro-mugen-game/src/online/mod.rs) (`src/online/`) | The game manifest and engine version, the online screens, the fight under a session. |
| [`retro-mugen`](../retro-mugen/src/online_carrier.rs) | The program: carries the desk every frame (`online_carrier.rs`) and logs the fight's numbers (`online_report.rs`). |
| [`retro-mugen-bot`](../retro-mugen-bot/README.md) | A peer without a window, played by `mugen-ai`. |
| [`lobby-service`](../lobby-service/README.md) | The service: a Worker in Rust with a `Room` per invite code and a `Matchmaker` per match key. |
| `mugen-fight` | `FightState::digest`, a hash of the whole fight state. Nothing about networks. |

The game never waits on the network. It leaves requests (`TransportRequest`) on a **desk**
(`TransportDesk`, in [`src/transport/transport_desk.rs`](src/transport/transport_desk.rs)), and the
host brings back events (`TransportEvent`), once a frame, as it does for files.
`NetplayTransport::carry` brings in what came before the game's update, and `NetplayTransport::send`
sends what the update wrote right after it, so a datagram leaves in the frame that wrote it.

### A match, from the title screen to the result

| Step | Who owns it |
|---|---|
| The title's **Online** item, the online menu, the notice that the opponent will see the player's public address. | `retro-mugen-game` (`OnlineScreen`, `OnlinePlay`) |
| The game data digest (from `data/online.manifest`, or worked out from the files), and with the engine version, the match key. | `retro-mugen-game` (`GameManifestLoader`, `match_key`) |
| A room or the queue: the request goes on the desk, a WebSocket goes to the service, a `Seated` comes back. | `netplay-transport`, `lobby-service` |
| The peer connection: WebRTC through `matchbox_socket`, signalled through the room. The two transports then greet each other ("ready" and an acknowledgement, both ways) before the game is told `PeerConnected`. | `netplay-transport` (`PeerWatch`) |
| The match flow, phase by phase (`MatchPhase` in [`src/match_flow/match_phase.rs`](src/match_flow/match_phase.rs)): | `netplay` (`MatchFlow`) |
| — **Greeting**: `Hello` both ways; the match keys are compared again. | |
| — **Rules**: seat 0 sends the rules. | |
| — **Picking**: the select screen. Each player moves only their own cursor; the other's is set from messages. In a room seat 0 picks the stage. | `retro-mugen-game` draws it |
| — **Loading**: seat 0 sends the agreed `MatchDescription`; each loads and sends what it loaded (`LoadedDigests`). | `retro-mugen-game` (`MatchEntriesLoader`) |
| — **Ready**: seat 0 sends `Start` once both loaded the same and its versus screen ended. | |
| — **Fighting**: the rollback session runs the fight; datagrams on the unreliable lane. | `netplay` (`RollbackSession`), `retro-mugen-game` (`OnlineFight`) |
| — **Result**: once the tick the match ended on is settled, each sends its result; they must be equal. | |
| — **After**: rematch (back through **Agreeing** to Loading), change characters (back to Picking), or leave. | |

Seat 0 owns whatever has one owner: the rules, the stage, the description, the start, and the
checkpoints of the fight. Seat 0 is the player who made the room, or who waited longer in the
queue. Each phase that waits on the other peer has a timeout (the `*_TIMEOUT_MILLISECONDS`
constants beside `MatchPhase`). `retro-mugen-bot` takes the same steps without the screens.

## Finding an opponent

### Rooms

**Create room** asks the service for a room and shows its code, six random decimal digits
(`RoomCode`, in [`netplay-protocol/src/room_code.rs`](../netplay-protocol/src/room_code.rs)). The
player reads it to a friend, who picks **Join room** and enters it. The creator is seat 0. A join
is refused when no room has that code, when the room is full, or when the joiner's match key
differs from the room's, naming the part that differs. A room deletes itself `ROOM_LIFETIME`
(two hours) after it was made (`lobby-service/src/limits.rs`).

### The queue

**Quick match** joins the queue: the player waits, with the socket open and saying nothing, until
the service pairs them. A queue match is played with the game's own rules, ignoring saved
settings, and a stage drawn from the match's seed.

The rule lives in one place,
[`lobby-service/src/queue_pairing.rs`](../lobby-service/src/queue_pairing.rs), and is
applied by [`lobby-service/src/matchmaker.rs`](../lobby-service/src/matchmaker.rs):

- **One matchmaker per match key.** Everyone in a queue has the same key; players with different
  keys never see each other. The matchmaker is a Durable Object named by the SHA-256 of the key.
- **Same continent, at once.** A waiting player is paired at once with another on the same
  continent.
- **Anyone, after the widening time.** A player who has waited `QUEUE_WIDENING_MILLISECONDS`
  (20 seconds) also accepts anyone. Two players on different continents meet only when **both**
  have widened.
- **Widening does not stop the near search.** A player who has widened is still found at once by
  a newcomer from their own continent.
- **Continent** is the one Cloudflare places the request on, its two-letter code (`EU`, `SA`…).
  When Cloudflare gives none, the continent is unknown: that player accepts anyone from the start,
  and meets other players of unknown continent at once.
- **First seat.** Of two players who meet, the one who waited longer is seat 0.
- **The service's clock decides.** Arrival times are the service's, and the matchmaker sets an
  alarm for the next moment someone widens. The client keeps no clock of the queue and sends
  nothing, so its socket can hibernate.
- The rule is applied, oldest waiter first, when someone arrives and when someone widens. A
  queue holds at most `QUEUE_CAPACITY` (512) players; the next is refused as busy.
- **When no room can be made.** If it fails as a newcomer arrives to a waiting partner, the
  newcomer is refused as busy and its socket closed: it must queue again. For a pair already
  waiting, paired by the alarm, the matchmaker tries again after `FIRST_RETRY_MILLISECONDS`
  (1 second), doubling up to `LONGEST_RETRY_MILLISECONDS` (30 seconds), while the pair waits.

Worked examples, with the 20-second widening:

| Who queues, and when | What happens |
|---|---|
| A (Europe) at 0 s, B (Europe) at 30 s | Paired at 30 s, as B arrives: same continent, and A's widening at 20 s changed nothing. A is seat 0. |
| A (Europe) at 0 s, C (South America) at 5 s | A widens at 20 s, but C has not. Paired at 25 s, when C widens too. A is seat 0. |
| A (Europe) at 0 s, C (South America) at 5 s, B (Europe) at 12 s | A and B paired at 12 s. C waits on. |
| U (unknown) at 0 s, E (Europe) at 3 s | U accepts anyone at once, E only from 23 s: paired at 23 s. U is seat 0. |

### The match key

Two players meet only when their `MatchKey` is equal
([`netplay-protocol/src/match_key.rs`](../netplay-protocol/src/match_key.rs)). It has three
parts:

- **The protocol version**, `WIRE_PROTOCOL_VERSION` ([`src/protocol_version.rs`](src/protocol_version.rs)):
  the version of everything two peers say to each other, messages and datagrams alike. Peers that
  would misread each other never meet.
- **The engine version**: the release and the commit built, such as `0.1.0+3cd1ecb2`
  (`engine_version`, worked out by `crates/retro-mugen-game/build.rs`). Two builds of different commits
  may run the same fight differently, which rollback cannot survive. A build that cannot name its
  commit is not offered online play.
- **The game data digest**: a SHA-256 over a manifest with one entry per character and stage and
  one each for the roster, the fight screen and the rules, each a hash of the files a fight is
  parsed from (`GameManifest`, in `crates/retro-mugen-game/src/online/`). Sprites, sounds, fonts and
  the motif's other screens are not in it. One different character file puts two people in
  different queues.

## Rollback, step by step

Rollback is how two games play one fight over a network that is slow, loses datagrams, delays
them and reorders them, without either game waiting for the other on every tick. The session is
`RollbackSession` in [`src/rollback/rollback_session.rs`](src/rollback/rollback_session.rs). It
runs anything that implements `Simulation` ([`src/rollback/simulation.rs`](src/rollback/simulation.rs)):
save, restore, advance one tick with every seat's buttons, and digest. In the game the simulation
is `FightSimulation`, the fight under `OnlineFight`.

### Ticks and buttons

The game's clock decides when a tick is due and calls `RollbackSession::advance` once for each.
A fight's ticks come at the rate its rules say, `fight_ticks_per_second` in `OnlineRules`
(`crates/retro-mugen-game/src/online/online_rules.rs`): `[Config] GameSpeed` with the game speed option.
In a room it comes from seat 0's settings, in the queue from the game's `mugen.cfg`; both peers run
at the rate seat 0 sent. The session counts ticks, not time, so where a number of ticks is given as a
time below, it is at 60 ticks a second, the usual rate. The silence notice and timeout are in
milliseconds whatever the rate.

Each call reads the local player's buttons (a `ButtonSet`, two bytes) and writes one datagram for
the other peer. Datagrams that arrive go to `RollbackSession::receive`.

### Input delay

A button read on tick `t` is played on tick `t + DEFAULT_INPUT_DELAY` (2 ticks), on both
machines. Those two ticks, 33 ms at 60 ticks a second, are a head start for the datagram on its way: a one-way trip
within the delay never needs correcting. A longer delay would hide more of the trip but makes the
game feel slow; 2 is the default the match description carries.

### Predicting the other player

When the other player's buttons for a tick have not arrived, the session does not wait: it
**predicts** them as the last ones it knows. Players hold the same buttons for many ticks in a
row, so most predictions are right.

A seat's buttons are **confirmed** up to the highest tick such that every tick before it has
arrived. A tick is **settled** once it is confirmed and the simulation has run it with the
confirmed buttons: results and digests are taken only from settled ticks
(`RollbackSession::settled_tick`).

### Saving every tick

Before each tick runs, the session saves the state (`SnapshotRing`, in
[`src/rollback/snapshot_ring.rs`](src/rollback/snapshot_ring.rs)). The snapshot of tick `t` is
the state before tick `t` ran. Saving is a copy into room made before the match, so it never
allocates.

### The correction

When real buttons arrive that differ from what a tick ran with, the session makes a
**correction** at its next advance: it restores the snapshot of the first tick that was wrong,
runs every tick from there to the present again with the buttons it now has, then runs the new
tick. The player sees the fight jump to where it should be. Its **depth** is how many ticks ran
again.

This only works because the fight is **deterministic**: the same state and the same buttons
give the same next state, on every machine, with no clock, randomness or file read inside it that
the other machine does not share. If the two games ever disagree, nothing brings them back
together; that is what the checks below catch.

One button press, as an example: both games level, the trip 3 ticks (50 ms at 60 ticks a second) each way, the default
delay.

| Tick | Game A, whose player presses | Game B |
|---|---|---|
| 100 | The press is read and kept for tick 102. A's datagram carries A's buttons through tick 102. | Runs tick 100, predicting A's buttons for it. |
| 101 | Runs tick 101. | Runs tick 101. |
| 102 | Runs tick 102 with the press: the punch begins. | Runs tick 102 on the prediction: no press. |
| 103 | Runs tick 103. | The datagram from tick 100 arrives: tick 102 was wrong. B restores the snapshot of 102, runs 102 again with the press (a correction of depth 1), then runs 103. |

B shows the punch one tick late, its first frame left out. Without the input delay, the
correction would have been three ticks deep.

### The prediction window and stalls

The session never runs more than the **prediction window**, `DEFAULT_PREDICTION_WINDOW`
(8 ticks), past its confirmed tick: further, the snapshots to correct from would not be kept, and
a correction would cost too much. When the window is used up, the advance runs no new tick: a
**stall**. It still sends its datagram, so the other peer keeps hearing from it. A stalled tick
is not run later; the game simply falls a tick behind the clock. With the delay, the window covers
a one-way trip of a little over 160 ms at 60 ticks a second (the note on `DEFAULT_PREDICTION_WINDOW` in
[`src/rollback/session_settings.rs`](src/rollback/session_settings.rs)). A stall can also come from
the other side: when the other peer has not acknowledged enough of this peer's buttons to keep a
new one (`INPUT_RING_TICKS`, 128 ticks).

### Keeping the two games level in time

Both games run at the same tick rate, but they did not start at the same moment, and their clocks and
frames drift. If one runs ahead, it predicts more and stalls more, while the other hardly
predicts. The **time sync** ([`src/rollback/time_sync.rs`](src/rollback/time_sync.rs)) measures
how far ahead this game is and, when the lead lasts, makes it **skip** a tick: the advance runs
no new tick, on purpose, and the other game gains one. Only the game ahead acts; the one behind
never runs faster.

**What is measured.** Each datagram says the tick its sender was on. On arrival, this game takes
its own tick less that one. If this game leads by `L` ticks and the trip is `T` ticks, that
gives `T + L`. The other game measures `T − L` and sends its measure in every datagram. The
difference is `2L`: the trip cancels out, and neither game needs the other's clock
(`TimeSync::doubled_advantage`, `RollbackSession::ticks_ahead`). That needs the trip to take as
long each way: a path steadily slower in one direction reads as a lead of half the difference,
even when both clocks agree.

**A late datagram is not a lead.** A real path often holds datagrams back for a tenth of a second
or more and then lets them go together. A held datagram measures a longer trip, which looks like
a lead. Such moments come in both directions and make both games wait in turn; they are not a
lead. So the measure is not an average: it is a low one of the last `ADVANTAGE_SAMPLES` (32, half
a second of datagrams), since holding can only raise a measure. It is not the very lowest either:
on a path where most datagrams wait in a queue, one now and then finds no queue and comes early,
so the `EARLY_SAMPLES_LEFT_OUT` (3) lowest are left out. Only a datagram newer than any before
is measured; an old one arriving late measures the trip, not the games.

**When a game skips.** A game skips one tick once it has measured itself ahead by more than a tick
(`MOST_DOUBLED_ADVANTAGE_KEPT`, 2 as twice the lead) on every due tick for
`TICKS_AHEAD_BEFORE_A_SKIP` (60 ticks, a second), and another every `SKIP_SPACING_TICKS`
(30 ticks) while the lead lasts: about the time a skip takes to show in both measures. A stall
waiting for the other peer that comes while a skip is due counts as that skip. Nothing is measured until the other game has
heard this one: before that, its measure is of nothing.

**The start of a match.** Seat 0 begins tick 0 as it sends `Start`; seat 1 begins when it
receives it, a one-way trip later, more if its versus screen took its time. So seat 0 begins
several ticks ahead. Giving that up a tick each half second would cost seconds of deeper
corrections and stalls, so during the start the game ahead skips its whole lead at once, one tick
after the other, at most `MOST_SKIPS_TO_LEVEL_THE_START` (10). Because it all goes on one
reading, the reading is careful: it is taken on a due tick, once everything that arrived before
it has been read; only from at least `SAMPLES_BEFORE_THE_START_IS_LEVELLED` (8) datagrams since
either game last left a tick out (a tick left out changes the lead, so the measures begin again);
and only once it has read the same on `DUE_TICKS_THE_START_LEAD_HOLDS` (3) due ticks in a row.
A lead of one tick is kept, as the usual rule keeps it. The start ends
`DUE_TICKS_THE_START_LASTS` (120 ticks, two seconds) after the game first hears the other,
levelled or not; then only the usual rule applies.

### What a datagram carries

One datagram per due tick, each way, laid out by hand in a fixed buffer (the table in
[`src/rollback/wire.rs`](src/rollback/wire.rs)):

- **Buttons, with redundancy**: every tick of this peer's buttons the other has not acknowledged,
  oldest first, at most `MAXIMUM_SENT_TICKS` (64). A lost datagram costs nothing: the next one
  carries the same buttons again.
- **An acknowledgement**: every tick of the receiver's buttons below this one has arrived.
- **The measure** for the time sync, and the tick the sender is on.
- **The clock and its echo**: the sender's clock, the newest clock it has from the receiver, and
  how long it held it. The receiver takes its clock now, less the clock echoed, less the time
  held: the round trip.
- **A checkpoint**: the tick both peers compare, and the sender's digest of it once settled.
- **The match identifier**, so that a late datagram of the match before a rematch is dropped.

The header is 35 bytes (`HEADER_BYTES`), each tick 2 bytes per seat, and a checkpoint up to 12
more. The largest datagram, `LARGEST_DATAGRAM`, is four seats for 64 ticks with a checkpoint:
559 bytes, under the 1200 bytes past which a datagram may be split on its way
(`UNSPLIT_DATAGRAM`). In a two-player match each sender holds one seat, so a datagram with
8 unacknowledged ticks is 51 bytes.

### What cannot be undone

A correction runs ticks again, but a sound already heard cannot be taken back. The fight hands
its sounds, sound stops, pans and rumbles to the host through a memory of the last
`TICKS_A_REQUEST_IS_REMEMBERED` (32) ticks (`crates/retro-mugen-game/src/fight_requests.rs`): a tick run
again asks for the same sound, and it is not played twice. A sound the corrected run no longer
asks for has been heard and stays heard. The memory reaches further back than any correction can:
`MAXIMUM_PREDICTION_WINDOW` is 30.

### When a game pauses

A browser stops running a page's frames while its tab is hidden; other hosts can freeze too. The
paused game sends nothing, so the other one runs on its predictions for the window, then stalls,
tick after tick, still sending. After `DEFAULT_NOTICE_MILLISECONDS` (1 second) of silence the
session reports `PeerQuiet` and the game shows "Waiting for the opponent" over the fight. After
`DEFAULT_TIMEOUT_MILLISECONDS` (5 seconds) it reports `PeerLost`, and the match ends with "The
connection to the other player was lost." If the paused game comes back before that, its
datagrams clear the notice and play goes on. On its side, a frame held up counts for at most the
notice time (`LONGEST_FRAME` in `crates/retro-mugen-game/src/online/online_play.rs`), so its own pause is
not taken for the other player's silence.

If the paused game comes back after the timeout, the other game has already ended the match and
sent `Leave` on the reliable lane before closing the connection. The returning game reads that
`Leave`, or sees the connection closed (`TransportEvent::PeerLeft`), and either way shows "The other
player left." If neither reaches it, its own session ends the match with "The connection to the
other player was lost." once the silence passes the timeout on its own clock.

## The three checks

Determinism is the whole bet, so three checks make sure two games really play the same fight.

1. **The match key, at pairing.** The service compares keys (a queue only holds one key; a room
   refuses a join whose key differs), and the peers compare them again in `Hello`. The player is
   told which part differs: "The other player has another version of retro-mugen.", "The other
   player's game data differs from yours.", or that the other game speaks another version of
   online play.
2. **What was loaded, before tick 0.** Each peer hashes the files of this match's entries again
   (each character, the stage, the fight screen, the rules; `MatchEntriesLoader`), digests the
   starting state, and sends them (`LoadedDigests`). Unequal, the match is refused before it
   starts: "The two games didn't load the same match:" and what differs. Hashing the entries and
   loading the fight are separate reads, so a file changed between the two is not caught here; a
   checkpoint catches it later, once it makes the fights differ.
3. **The state, during the fight.** Seat 0 opens a **checkpoint**, a tick, at most every
   `DEFAULT_DIGEST_INTERVAL` (30 ticks); one is open at a time, so under a long trip they come
   further apart. Each peer digests the state after it once that tick is settled,
   and repeats the digest in every datagram until both have compared it
   ([`src/rollback/checkpoint_exchange.rs`](src/rollback/checkpoint_exchange.rs)). A difference
   is `SessionEvent::OutOfSync`, and the match ends on both sides: "The two games no longer play
   the same fight. They parted at tick …". The game logs an out-of-sync report with the versions,
   the key, both digests and the last buttons (`out_of_sync_report`); the bot prints it.

The results are compared too: two games that saw the match end differently say so.

## Reading the numbers

During a fight the bot prints, and the program logs (the browser's console on the web), a line
every `REPORT_INTERVAL` (5 seconds), and a summary of the whole fight at its end. The session
part of the line is `StatisticsLine` in
[`src/rollback/session_statistics.rs`](src/rollback/session_statistics.rs); the bot adds its
times in `crates/retro-mugen-bot/src/fight_report.rs`, the program in
`crates/retro-mugen/src/online_report.rs`.

An example of the bot's line, its numbers made up to show the format:

```text
[   37.512] link, last 5 s: rtt 64 ms (58-97), ahead 0 | ticks 299, predicted 2.3 avg 5 most | again 118 in 61, deepest 3 | stalls 0 (peer 0, room 0, limit 0), skips 1 (5/2) | datagrams 300, gap 41 ms, 0 long, 3 late, 0 dropped | advance 0.38/1.12 ms ×239, again 0.95/2.40 ms ×61
```

The program's line begins `online fight, last 5 s:` and ends `| update …, with corrections …`;
the summaries begin `link, whole fight (…):` and `online fight, whole:`. An interval's line counts
what happened in those 5 seconds; a summary counts the whole fight.

| Field | Meaning |
|---|---|
| `rtt 64 ms (58-97)` | The round trip: smoothed (each sample moves it an eighth of the way, as TCP smooths its own), then the least and the most measured. |
| `ahead 0` | How many ticks this game runs ahead of the other, as the time sync measures it now; behind when negative. |
| `ticks 299` | New ticks run. With stalls and skips they make up the ticks that came due. |
| `predicted 2.3 avg 5 most` | For each new tick, how many ticks from the confirmed one through it ran on predicted buttons: the average and the most. |
| `again 118 in 61, deepest 3` | Ticks run again, in how many corrections, and the deepest correction. |
| `stalls 0 (peer 0, room 0, limit 0)` | Stalls, by cause: the window used up waiting for the other peer's buttons; no room for this peer's own buttons; the session's last tick reached. |
| `skips 1 (5/2)` | Ticks skipped by the time sync, and the two measures (this game's, the other's) at the last skip. |
| `datagrams 300, gap 41 ms, 0 long, 3 late, 0 dropped` | Datagrams received; the longest gap between two; the gaps over `LONG_GAP_MILLISECONDS` (50 ms); those that came after a newer one; those dropped (another match's, or malformed). |
| `advance 0.38/1.12 ms ×239, again …` | The bot: how long `advance` took, average/longest and how many, apart for the advances that made a correction. The program says `update`, the game's whole update, on frames that ran ticks. |

**The least round trip is the honest floor.** Each sample is the path's own time plus whatever
waited on the way: a queue in a router, a wireless hop holding datagrams back. Nothing can make a
sample shorter than the path. So the least is the best measure of the network itself, and the
distance from it to the smoothed and the most is waiting, which is where stalls and long gaps
come from.

**What healthy looks like.** On a near connection the round trip is small and steady, predictions
average a tick or two, corrections are shallow, and stalls, long gaps and skips are none or
almost none. On a far one the predictions run longer and corrections go deeper, still within the
window. Stalls waiting for the peer appear once the one-way trip, with its jitter, goes past what
the window and the delay cover. Some skips at seat 0 in a fight's first line are normal: that is
the start's lead given up. Skips that keep coming later mean the two clocks or frame rates drift.

## Reading the connection log

Before the fight, the transport logs how the connection to the other player was made, each line's
text starting `online play:`, in the game's log (the terminal on desktop, the browser's console on
the web, after the engine's `[INFO netplay_transport::…]`) and in the bot's (after its seconds, a
warning marked `warning:`, as below). No line holds an address, a port, an mDNS name or a
credential. The lines, in order, with made-up times:

1. The seat, from the program (`crates/retro-mugen/src/online_carrier.rs`) or the bot: the relay,
   then the ICE servers as the peer connection is given them.
   `online play: ICE servers stun:stun.example.org:3478, turn:relay.example.org:3478?transport=udp`
2. The signalling, from the transport's signaller
   (`../netplay-transport/src/handshake_timeline.rs`), each step at its time since the signal socket
   opened and, in brackets, since the step before:
   ```text
   online play: signalling at 0 ms: the signal socket opened, 212 ms after the seat
   online play: signalling at 1202 ms (+1202 ms): the other player was announced; this game makes the offer
   online play: signalling at 1452 ms (+250 ms): this game's offer was handed to the signal socket, with 3 candidates: 1 host, 2 srflx, 0 prflx, 0 relay, over udp, IPv6 among them
   online play: signalling at 1702 ms (+250 ms): the other game's answer arrived, with 2 candidates: 1 host, 1 srflx, 0 prflx, 0 relay, over udp, no IPv6
   ```
   The game told of the other seat makes the offer; the other answers, and its first line says
   `the other game makes the offer` as the offer arrives. Candidates trickled after a description
   (a native game trickles all of its own) get a line for the first each way and one when a side
   says it has no more, `this game has trickled all its candidates: …`, never one each; their
   totals are in the outcome's line. `the other player left the room` ends it when the room says
   so.
3. The diagnosis. When this game's description is handed to the signal socket more than
   `SLOW_DESCRIPTION_MILLISECONDS` (3 seconds) after it could have been (the offer after the other
   player was announced, the answer after the offer arrived), a warning gives the time. In a
   browser, matchbox 0.15 hands a description over only once the browser has listed all its
   network addresses, and a STUN or TURN server that never answers holds that list up for tens of
   seconds, so there the warning names that cause:
   ```text
   warning: online play: this machine took 39750 ms to produce its answer; matchbox waits until the browser has listed its network addresses, so a STUN or TURN server of the seat is probably unreachable from this machine (the browser peer connection lines name it)
   ```
   A native game hands its descriptions over as soon as they are made, before its addresses are
   listed, so its warning gives the time only (`this machine took … ms to produce its answer`).
   On the side that waited, when the answer comes that late after its offer, the other machine's
   platform is not known, so the cause is a possibility:
   ```text
   warning: online play: the other player's machine answered 39750 ms after this game's offer; if it is a browser, it may have been listing its network addresses past an unreachable STUN or TURN server
   ```
   These come when the description finally passes, which may be after the deadline below: the
   transport keeps the abandoned connection until its handshake is over. The browser's own lines
   (5.) measure the listing itself.
4. The outcome, from the peer connection (`../netplay-transport/src/peer_connection.rs`): once the
   two games greeted each other, then once matchbox knows the candidate pair (about a second; it
   is looked for a few times a second for as long as the peer stays connected):
   ```text
   online play: connected to the other player 1840 ms after it was announced; trickled: sent no candidates, received 4 candidates: 2 host, 1 srflx, 1 prflx, 0 relay, over udp, no IPv6
   online play: the connection to the other player is direct, srflx to host
   ```
   (`goes through a relay, relay to host` when a relay carries it). When
   `PEER_CONNECT_DEADLINE_MILLISECONDS` (30 seconds) passes first, one warning says how far the
   handshake got, and whose machine it was waiting on:
   ```text
   warning: online play: the other player was not reached 30000 ms after it was known to be there, the descriptions did not cross; the other player was announced at 1202 ms, this game makes the offer; this game's offer was handed over at 1452 ms; no answer 29750 ms later (a browser answers only once it has listed its network addresses); trickled: sent no candidates, received no candidates
   ```
   When this game's own description was still missing, the line says only that (`this game's
   answer had not been handed over … ms later`); in a browser it adds that the browser's own
   lines (5.) tell whether it was listing its network addresses.
   `the descriptions crossed, but the connection (ICE, DTLS or the data channels) did not open`,
   on the side that offered and saw the answer arrive, means both descriptions passed but matchbox
   never said the peer connected, which it does only once the data channels are open; the
   browser's own lines (5.) say which state it reached. The side that answered cannot know that
   its answer was passed on, so it says `the offer arrived and this game's answer was handed to
   the signal socket, but the connection did not open`. A relay helps when ICE found no working pair. `its peer connection was up, but the
   greeting did not finish` means the data channels opened but the transport's greeting did not cross,
   and `the peer connection to the other player failed before it was greeted` that matchbox
   reported the connection lost before the deadline.
5. In a browser only, the browser's own view of its peer connections
   (`../netplay-transport/src/browser_peer_watch.rs`), numbered in the page:
   ```text
   online play: browser peer connection 1: listing its network addresses, 3 ms after it was made
   online play: browser peer connection 1: the ICE server stun:stun.example.org:3478 failed with error 701: STUN binding request timed out. (39887 ms after it was made)
   online play: browser peer connection 1: listed its network addresses in 39750 ms
   online play: browser peer connection 1: ICE checking, 39910 ms after it was made
   online play: browser peer connection 1: connection connected, 40120 ms after it was made
   online play: browser peer connection 1: the chosen candidate pair is srflx to host, over udp
   ```
   An ICE server error names the server that did not answer; a connection tells at most four,
   then says that more came.

## Trying it locally

Start the service on this machine ([its operator guide](../lobby-service/operator-guide.md#running-it-locally)
has what it needs and the smoke test). From `crates/lobby-service`:

```sh
npx wrangler@4.164.0 dev --ip 127.0.0.1 --port 8787 --var QUEUE_TEST_CONTINENTS:allowed
```

Then, from the repository's root, a game, the web build, or a bot against it
([`CONTRIBUTING.md`](../../CONTRIBUTING.md) for the game,
[`build.sh`](../retro-mugen/web/build.sh) for the web, [`retro-mugen-bot`](../retro-mugen-bot/README.md) for the bot's options):

```sh
RETRO_MUGEN_ONLINE_SERVICE=ws://127.0.0.1:8787 cargo run -p retro-mugen --features native -- --content /path/to/mugen
crates/retro-mugen/web/build.sh && python3 crates/retro-mugen/web/serve.py --port 3000   # content linked as build.sh says; open http://127.0.0.1:3000/?online=ws://127.0.0.1:8787
cargo run -p retro-mugen-bot --release -- --game /path/to/mugen --service ws://127.0.0.1:8787 --queue
```

Both sides need the same game files and builds of the same commit (the engine version names the
commit, not uncommitted changes). Two players on one machine share a continent, so they meet in
the queue at once. To try a slower network, give the bot `--extra-latency <milliseconds>`.

Without a network at all, the tests play two sessions against each other through
`ScriptedTransport`, which loses, delays, repeats and reorders as a seed says:
`cargo test -p netplay`. Two studies print what sessions measure over timed paths:
`cargo test -p netplay --release --test paced_hosts -- --ignored --nocapture`, and the same
with `--test connection_study`.

## Known limits

- **Direct connections first, a relay if one is configured.** The peers connect directly when
  they can, which is free and has the least delay, but each player can see the other's public
  address; the game says so before the first match. Some pairs of networks cannot reach each other
  directly (a router that gives a different port to each destination lets no direct path through)
  and need a TURN relay. The service runs none: an operator can configure a relay provider, which
  the service asks for each seat's relay and credential
  ([the lobby's operator guide](../lobby-service/operator-guide.md#relays-from-a-provider)). Without one
  the service hands out only STUN servers (`ICE_SERVERS`), and such a pair gives up after
  `PEER_CONNECT_DEADLINE_MILLISECONDS` (30 seconds) with "No way to the other player's machine was
  found." A relay that is down leaves the players who needed it in the same place. A relay does not hide
  addresses: the candidates the two games exchange still carry them.
- **The window against a path that holds datagrams.** A path that holds datagrams back for longer
  than the prediction window and the delay cover makes the game stall each time, however short its
  usual trip.
- **Not built**: more than two peers (the session and the wire
  are written for `INPUT_SEATS`, 4), team modes other than single fighters, spectators,
  reconnection, accounts, sending game content between players. No host keeps a replay
  yet, though the game makes one (`ReplayRecord`). Equal results across hosts are evidenced for
  stock content only. The libretro core offers no online play, nor does Android before 7.0.

## Where to look

- The session: [`src/rollback/rollback_session.rs`](src/rollback/rollback_session.rs) (`advance`, `receive`, `correct`, `stall_cause`).
- Predictions and confirmed buttons: [`src/rollback/seat_timeline.rs`](src/rollback/seat_timeline.rs).
- Snapshots: [`src/rollback/snapshot_ring.rs`](src/rollback/snapshot_ring.rs).
- The time sync and skips: [`src/rollback/time_sync.rs`](src/rollback/time_sync.rs).
- Checkpoints: [`src/rollback/checkpoint_exchange.rs`](src/rollback/checkpoint_exchange.rs).
- The datagram layout: [`src/rollback/wire.rs`](src/rollback/wire.rs).
- The defaults and bounds: [`src/rollback/session_settings.rs`](src/rollback/session_settings.rs).
- The numbers: [`src/rollback/session_statistics.rs`](src/rollback/session_statistics.rs).
- The match flow: [`src/match_flow/flow.rs`](src/match_flow/flow.rs) and [`src/match_flow/match_message.rs`](src/match_flow/match_message.rs).
- The desk: [`src/transport/transport_desk.rs`](src/transport/transport_desk.rs); the scripted
  transport for tests: [`src/transport/scripted_transport.rs`](src/transport/scripted_transport.rs).
- The network:
  [`../netplay-transport/src/netplay_transport.rs`](../netplay-transport/src/netplay_transport.rs),
  [`../netplay-transport/src/peer_watch.rs`](../netplay-transport/src/peer_watch.rs).
- The match key and room code: [`../netplay-protocol/src/match_key.rs`](../netplay-protocol/src/match_key.rs).
- The queue's rule: [`../lobby-service/src/queue_pairing.rs`](../lobby-service/src/queue_pairing.rs); rooms: [`../lobby-service/src/room.rs`](../lobby-service/src/room.rs).
- The fight under a session: [`../retro-mugen-game/src/online/online_fight.rs`](../retro-mugen-game/src/online/online_fight.rs), [`../retro-mugen-game/src/online/fight_simulation.rs`](../retro-mugen-game/src/online/fight_simulation.rs).
- Online play in the game's flow: [`../retro-mugen-game/src/online/online_play.rs`](../retro-mugen-game/src/online/online_play.rs).
- The game manifest: [`../retro-mugen-game/src/online/game_manifest.rs`](../retro-mugen-game/src/online/game_manifest.rs).
- The bot: [`../retro-mugen-bot/src/online_bot.rs`](../retro-mugen-bot/src/online_bot.rs).
- The tests: [`tests/two_sessions.rs`](tests/two_sessions.rs) (held to a run that never predicts), [`tests/paced_hosts.rs`](tests/paced_hosts.rs), [`tests/match_flow.rs`](tests/match_flow.rs), [`tests/allocates_nothing.rs`](tests/allocates_nothing.rs).
