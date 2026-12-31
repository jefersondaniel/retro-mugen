# netplay

`netplay` keeps two copies of a fight in step while only button presses travel between them.
Use it to add online play with rollback to a game that runs in fixed ticks.

You supply a game that can save, restore and run one tick, and you carry the bytes between the two machines. The game can be your own: it doesn't have to be a M.U.G.E.N fight.

**Rollback** means that neither game waits for every press to arrive. Each one guesses that the other player still holds the same buttons. When the guess was wrong, it goes back to the first wrong tick and runs from there again.

## Add the crate

Add these entries to your application's `Cargo.toml`. `mugen-input` has the button types.

```toml
[dependencies]
netplay = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-input = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## First example

This small game counts how many ticks each player has held A. Two copies run in one program, with no network. The first player holds A, but the second copy hears nothing for five ticks and guesses wrong. Then one datagram arrives and the second copy corrects itself.

```rust
use mugen_input::{ButtonSet, PlayerButton};
use netplay::{
    DatagramBytes, RollbackSession, SeatSet, SessionSeats, SessionSettings, SessionSetupError,
    Simulation, INPUT_SEATS,
};

struct HoldCounter {
    ticks_held: [u32; INPUT_SEATS],
}

fn main() -> Result<(), SessionSetupError> {
    // A seat is a player's place in the match. A button is played two ticks after it is read.
    let settings = SessionSettings { input_delay: 2, ..SessionSettings::default() };
    let (seat_0, seat_1) = (SeatSet::one(0), SeatSet::one(1));
    let mut first_game = HoldCounter { ticks_held: [0; INPUT_SEATS] };
    let mut second_game = HoldCounter { ticks_held: [0; INPUT_SEATS] };
    let first_seats = SessionSeats { local: seat_0, remote: seat_1 };
    let second_seats = SessionSeats { local: seat_1, remote: seat_0 };
    let mut first = RollbackSession::new(settings, first_seats, &first_game)?;
    let mut second = RollbackSession::new(settings, second_seats, &second_game)?;

    let nothing = [ButtonSet::EMPTY; INPUT_SEATS];
    let mut holding_a = nothing;
    holding_a[0] = ButtonSet::EMPTY.with(PlayerButton::A);
    let mut from_first = DatagramBytes::new();
    let mut from_second = DatagramBytes::new();

    // Five ticks, 16 milliseconds apart, with every datagram lost.
    for tick in 0..5 {
        first.advance(tick * 16, &holding_a, &mut first_game, &mut from_first);
        second.advance(tick * 16, &nothing, &mut second_game, &mut from_second);
    }
    assert_eq!(first_game.ticks_held[0], 3);
    assert_eq!(second_game.ticks_held[0], 0);

    // The newest datagram also carries the buttons of the lost ones.
    second.receive(from_first.as_slice(), 80);
    let report = second.advance(80, &nothing, &mut second_game, &mut from_second);
    first.advance(80, &holding_a, &mut first_game, &mut from_first);

    // The second copy ran ticks 2, 3 and 4 again, then tick 5. The two games agree.
    assert_eq!(report.replayed_ticks, 3);
    assert_eq!(second_game.ticks_held, [4, 0, 0, 0]);
    assert_eq!(second_game.ticks_held, first_game.ticks_held);
    Ok(())
}

impl Simulation for HoldCounter {
    type Saved = [u32; INPUT_SEATS];

    fn new_saved(&self) -> Self::Saved {
        [0; INPUT_SEATS]
    }

    fn save(&self, into: &mut Self::Saved) {
        *into = self.ticks_held;
    }

    fn restore(&mut self, from: &Self::Saved) {
        self.ticks_held = *from;
    }

    fn advance(&mut self, buttons: &[ButtonSet; INPUT_SEATS], _replayed: bool) {
        for (ticks, held) in self.ticks_held.iter_mut().zip(buttons) {
            *ticks += u32::from(held.contains(PlayerButton::A));
        }
    }

    // The two copies compare this number to find out whether they still agree.
    fn digest(&self) -> u64 {
        self.ticks_held.iter().fold(0, |hash, ticks| hash * 31 + u64::from(*ticks))
    }
}
```

## Using it in a host

Make one session per match, with the same `SessionSettings` on both machines and a new `match_identifier` for each rematch. During the match:

1. Pass every datagram that arrives to `receive`, with the milliseconds since the match began.
2. Call `advance` once for each tick that is due, then send the datagram it wrote. Send it even when no new tick ran, so the other game keeps hearing from yours.
3. Read `events` in the report. `PeerQuiet` and `PeerLost` tell you about silence. `OutOfSync` means that the two games differ, and `PeerMisbehaved` that they can no longer be compared: end the match on either. After `TickLimitReached`, no more ticks run.
4. Take the winner only once `settled_tick` has reached the tick the match ended on.

Your simulation must give the same result for the same buttons on every machine: no clock, no unshared random numbers. When `replayed` is true, the tick has run before, so don't play its sounds twice.

If you have your own connection, `RollbackSession` is all you need. Otherwise, leave datagrams on a `TransportDesk`, which [`netplay-transport`](../netplay-transport/) carries over WebRTC. For tests, `ScriptedTransport` joins two desks in memory and can lose, delay and reorder datagrams. `MatchFlow` lets two games agree on characters, stage and rules before a fight.

## Limits

- A session joins two machines. They can share up to four seats, but `MatchFlow` handles two players.
- Input is a `ButtonSet`: four directions, six attack buttons and Start. It has no analogue values.
- By default a game runs at most eight ticks past the last one whose buttons it knows. After that, `advance` reports `NewTick::Stalled` until more arrive.

## Further reading

- Learn how a whole online match works, from finding an opponent to rollback. [How online play works](online-play.md)
- Find out what the numbers in a fight's log mean, or why two players didn't connect. [Reading the numbers](online-play.md#reading-the-numbers) · [Reading the connection log](online-play.md#reading-the-connection-log)
- Open the Rust API from the checkout with `cargo doc -p netplay --open`. [Public exports](src/lib.rs)
- See which messages the games and the lobby exchange, or find another part of the engine. [Online protocol](https://jefersondaniel.com/retro-mugen/host/protocol/) · [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
