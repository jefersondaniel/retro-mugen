//! Times what the computer costs a fight: a fight it plays, one computer player by itself, four
//! at once and what saving them costs, warm and cold, and what a character's rehearsal and its
//! crossing to a background worker cost before its first fight.

use mugen_ai::{
    CharacterBriefs, ComputerPlayer, ComputerSeat, ComputerSeats, Policy, Rehearsal, REHEARSAL_PLAYER_TICKS,
};
use mugen_characters::CharacterData;
use mugen_fight::FightData;
use mugen_input::ButtonSet;

use crate::computer_fights::{computer_data, seats_of, SeatedFight};
use crate::fight_benchmark::{costs_of, describe, pollute, timed_fight, TickCosts, CACHE_POLLUTION_BYTES};
use crate::scripted_fight::{new_fight, simul_data, FightScript, TICKS};

/// The level whose computer player is timed by itself: the hardest, which decides most often
/// and weighs the most moves.
const TIMED_LEVEL: i32 = 8;
const TIMED_SEED: i32 = 1;
/// How many root players a fight of two against two has, each with a computer player when
/// the computer plays them all.
const FOUR_SEATS: usize = 4;
const NOTHING_HELD: [ButtonSet; 2] = [ButtonSet::EMPTY; 2];

/// One run through the fight of `data`, timing each tick, the computer playing everyone no
/// person plays and the script pressing for its people.
fn timed_computer_fight(data: FightData, now: &dyn Fn() -> f64, pollution: Option<&mut [u32]>) -> TickCosts {
    let mut computers = seats_of(&new_fight(data), &data);
    let briefs = CharacterBriefs::of_fight(&data);
    let mut script = FightScript::new();
    timed_fight(data, || script.next(), &mut computers.lent(&briefs), now, pollution)
}

/// The same, with the computer playing both sides and the script pressing nothing.
fn timed_all_computer_fight(data: FightData, now: &dyn Fn() -> f64, pollution: Option<&mut [u32]>) -> TickCosts {
    let mut computers = seats_of(&new_fight(data), &data);
    let briefs = CharacterBriefs::of_fight(&data);
    timed_fight(data, || NOTHING_HELD, &mut computers.lent(&briefs), now, pollution)
}

/// One run through a fight the computer plays, timing what one more computer player costs on
/// each tick: a player of the hardest level, kept here and shown the first root player's side
/// of the fight as the fight's own are, which is everything a tick does for a computer player.
fn timed_computer_player(data: FightData, now: &dyn Fn() -> f64, mut pollution: Option<&mut [u32]>) -> TickCosts {
    let data = computer_data(data);
    let mut seated = SeatedFight::new(data);
    let briefs = CharacterBriefs::of_fight(&data);
    let mut seat = ComputerSeat::new(0, TIMED_LEVEL, Policy::Adaptive, TIMED_SEED);
    let mut samples = Vec::with_capacity(TICKS);
    for _ in 0..TICKS {
        pollute(pollution.as_deref_mut());
        let fought = seated.fight.is_fought();
        let start = now();
        std::hint::black_box(seat.hold(&seated.fight, &data, &briefs, fought));
        samples.push((now() - start) / 1000.0);
        seated.tick(&data, &briefs, NOTHING_HELD);
    }
    costs_of(&mut samples)
}

/// What saves of a fight the computer plays cost, the fight with its computer players.
fn timed_saves(data: FightData, now: &dyn Fn() -> f64, mut pollution: Option<&mut [u32]>) -> TickCosts {
    let data = computer_data(data);
    let mut seated = SeatedFight::new(data);
    let briefs = CharacterBriefs::of_fight(&data);
    let mut saved = seated.clone();
    let mut samples = Vec::with_capacity(TICKS);
    for _ in 0..TICKS {
        pollute(pollution.as_deref_mut());
        let start = now();
        saved.clone_from(&seated);
        std::hint::black_box(&saved);
        samples.push((now() - start) / 1000.0);
        seated.tick(&data, &briefs, NOTHING_HELD);
    }
    costs_of(&mut samples)
}

/// What the computer players of a fight of two against two cost together, all four at the
/// hardest level, and what keeping them in a save costs.
struct FourComputerCosts {
    /// What the four of them take on one tick, all told.
    together: TickCosts,
    /// What copying the fight's computer players over an older copy takes, as a save does.
    copies: TickCosts,
    seat_bytes: usize,
    snapshot_bytes: usize,
}

/// One run through a fight of two against two the computer plays on all four at the hardest
/// level. Before each tick, copies of the fight's own four seats are shown the fight as the
/// tick is about to show it to them, and what the four take together is timed: on the ticks
/// several of them decide at once, that is what the tick pays. Then the fight's computer
/// players are copied over an older copy of them, as each save of the fight does.
fn timed_four_computers(
    data: FightData,
    now: &dyn Fn() -> f64,
    mut pollution: Option<&mut [u32]>,
) -> FourComputerCosts {
    let data = simul_data(data).with_ai_levels([TIMED_LEVEL; 2]);
    let mut seated = SeatedFight::new(data);
    let briefs = CharacterBriefs::of_fight(&data);
    let mut saved: ComputerSeats = seated.computers.clone();
    let mut together = Vec::with_capacity(TICKS);
    let mut copies = Vec::with_capacity(TICKS);
    let mut seats = Vec::with_capacity(FOUR_SEATS);
    for _ in 0..TICKS {
        seats.clear();
        seats.extend_from_slice(seated.computers.seats());
        pollute(pollution.as_deref_mut());
        let fought = seated.fight.is_fought();
        let start = now();
        for seat in &mut seats {
            std::hint::black_box(seat.hold(&seated.fight, &data, &briefs, fought));
        }
        together.push((now() - start) / 1000.0);
        pollute(pollution.as_deref_mut());
        let start = now();
        saved.clone_from(&seated.computers);
        std::hint::black_box(&saved);
        copies.push((now() - start) / 1000.0);
        seated.tick(&data, &briefs, NOTHING_HELD);
    }
    FourComputerCosts {
        together: costs_of(&mut together),
        copies: costs_of(&mut copies),
        seat_bytes: std::mem::size_of::<ComputerSeat>(),
        snapshot_bytes: std::mem::size_of_val(seated.computers.seats()),
    }
}

/// How many times a character is encoded and decoded: the least of them is what it costs once
/// its memory is warm.
const CROSSINGS: usize = 5;

/// Encodes `character` as the engine does for a background worker with a memory of its own, a
/// browser's, decodes it, and prints what it comes to in bytes and what each way cost. `now`
/// answers nanoseconds.
pub fn timed_crossing(character: &CharacterData, now: &dyn Fn() -> f64, print: &mut dyn FnMut(String)) {
    const NANOSECONDS_PER_MILLISECOND: f64 = 1e6;
    let mut encoding = f64::MAX;
    let mut decoding = f64::MAX;
    let mut bytes = 0;
    for _ in 0..CROSSINGS {
        let start = now();
        let encoded = postcard::to_allocvec(character).expect("a character encodes");
        let between = now();
        let decoded: CharacterData = postcard::from_bytes(&encoded).expect("and decodes");
        let end = now();
        encoding = encoding.min(between - start);
        decoding = decoding.min(end - between);
        bytes = encoded.len();
        std::hint::black_box(decoded);
    }
    print(format!(
        "crossing to a worker: {bytes} bytes, {:.2} ms to encode, {:.2} ms to decode",
        encoding / NANOSECONDS_PER_MILLISECOND,
        decoding / NANOSECONDS_PER_MILLISECOND,
    ));
}

/// Rehearses `character`, whose catalog is the one its files give, prints what that cost, and
/// puts what was measured into the catalog, as a game does before the character's first fight.
/// `now` answers nanoseconds.
pub fn timed_rehearsal(
    character: &mut CharacterData,
    game_width: u32,
    now: &dyn Fn() -> f64,
    print: &mut dyn FnMut(String),
) {
    const NANOSECONDS_PER_MILLISECOND: f64 = 1e6;
    const NANOSECONDS_PER_MICROSECOND: f64 = 1e3;
    let start = now();
    let mut rehearsal = Rehearsal::new(character, game_width);
    let set_up = now();
    while !rehearsal.advance(character, u32::MAX) {}
    let ran = now() - set_up;
    let measured = rehearsal.into_measurements();
    let counters = measured.counters;
    print(format!(
        "a rehearsal: {:.1} ms to set up, {:.1} ms to run {} ticks ({} of the {REHEARSAL_PLAYER_TICKS} player-ticks allowed, {} players at most), {:.1} us per tick; {} attacks measured, finished {}, digest {:016x}",
        (set_up - start) / NANOSECONDS_PER_MILLISECOND,
        ran / NANOSECONDS_PER_MILLISECOND,
        counters.ticks,
        counters.player_ticks,
        counters.most_players,
        ran / NANOSECONDS_PER_MICROSECOND / counters.ticks.max(1) as f64,
        measured.attacks.len(),
        counters.finished,
        measured.digest(),
    ));
    character.moves.take_measurements(measured);
}

/// Prints what the computer costs a fight, warm and then cold.
pub fn benchmark(data: FightData, now: &dyn Fn() -> f64, print: &mut dyn FnMut(String)) {
    let mut pollution = vec![0u32; CACHE_POLLUTION_BYTES / std::mem::size_of::<u32>()];
    // The first run is what a device's code and data take to settle.
    timed_all_computer_fight(computer_data(data), now, None);
    print(describe(
        "computer cold",
        &timed_all_computer_fight(computer_data(data), now, Some(&mut pollution)),
    ));
    for (caches, player) in [
        ("warm", timed_computer_player(data, now, None)),
        ("cold", timed_computer_player(data, now, Some(&mut pollution))),
    ] {
        print(format!(
            "one computer player at level {TIMED_LEVEL}, {caches}: mean {:.2} median {:.2} p95 {:.2} p99 {:.2} worst {:.1} us per tick; it holds {} bytes",
            player.mean,
            player.median,
            player.near_worst,
            player.worst_percent,
            player.worst,
            std::mem::size_of::<ComputerPlayer>()
        ));
    }
    for (caches, save) in [
        ("warm", timed_saves(data, now, None)),
        ("cold", timed_saves(data, now, Some(&mut pollution))),
    ] {
        print(format!(
            "a save of a fight the computer plays, with its computer players, {caches}: mean {:.1} median {:.1} p99 {:.1} worst {:.1} us per save",
            save.mean, save.median, save.worst_percent, save.worst
        ));
    }
    // Four characters at once: the script's people lead each side, with the computer as their
    // partners, then the computer on all four.
    let two_against_two = simul_data(data);
    print(describe(
        "two against two cold",
        &timed_computer_fight(two_against_two, now, Some(&mut pollution)),
    ));
    print(describe(
        "two against two computer cold",
        &timed_all_computer_fight(computer_data(two_against_two), now, Some(&mut pollution)),
    ));
    // Every computer player of a fight of two against two at once: what a frame pays for the
    // four of them, and what a save pays to keep them.
    for (caches, four) in [
        ("warm", timed_four_computers(data, now, None)),
        ("cold", timed_four_computers(data, now, Some(&mut pollution))),
    ] {
        print(format!(
            "four computer players at level {TIMED_LEVEL} together, two against two, {caches}: mean {:.2} median {:.2} p99 {:.2} worst {:.1} us per tick",
            four.together.mean, four.together.median, four.together.worst_percent, four.together.worst
        ));
        print(format!(
            "a copy of the four computer players over an older one, {caches}: mean {:.2} median {:.2} p99 {:.2} worst {:.1} us per copy; a seat holds {} bytes, the four {} bytes",
            four.copies.mean, four.copies.median, four.copies.worst_percent, four.copies.worst, four.seat_bytes, four.snapshot_bytes
        ));
    }
}
