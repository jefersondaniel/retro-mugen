//! Rehearses a character and prints what was measured beside what its files said: how it gets
//! about, each attacking move as its catalog had it and as it was seen, what became of every
//! move, and what the rehearsal cost in ticks, time and memory. It is how to check the
//! measuring against a character whose files are known to be right, and to see how much of a
//! character a rehearsal reaches.
//!
//! ```text
//! cargo run --release -p mugen-ai --example move_rehearsal -- <game folder> <character .def> [width] [--slices]
//! ```
//!
//! Lines that start with `#` are for reading; the others are tab-separated, a `move` or a
//! `movement` each, under a `#columns` line that names their columns. `--slices` rehearses
//! twice more, in runs of one and of seven of the allowance's player-ticks, and says whether
//! all three came to the same. For a character no buttons could be read for some moves of, it
//! prints what pressing buttons found: an `unreached` line for each such entry and a `found`
//! line for each move found, with what came of it when it was rehearsed.

#[path = "../../mugen-fight/examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;
#[path = "support/mode_report.rs"]
mod mode_report;
#[path = "support/peak_allocator.rs"]
mod peak_allocator;
#[path = "support/rehearsed_files.rs"]
#[allow(dead_code)]
mod rehearsed_files;

use std::path::PathBuf;
use std::time::Instant;

use mugen_ai::{ProbedVariant, Rehearsal, Witness, MODE_PLAYER_TICKS, PROBE_PLAYER_TICKS, REHEARSAL_PLAYER_TICKS};
use mugen_characters::{
    AttackProfile, CharacterData, DistanceSpan, HostileSpan, JumpArc, MoveCatalog, MoveMeasurements, MoveWay,
    PressOutcome, PressedFrom, ProbedEntry, RehearsedMove, Stance,
};
use mugen_commands::RecipeFrame;
use mugen_expressions::StateType;
use mugen_input::PlayerButton;

use fight_files::{CharacterText, DiskFiles};

const GAME_WIDTH: u32 = 640;
/// The sizes of the runs the slicing check cuts a rehearsal into.
const SLICES: [u32; 2] = [1, 7];
const BYTES_PER_KIBIBYTE: usize = 1024;
/// The runs a rehearsal is cut into to time its pressing of buttons alone.
const PROBE_SLICE: u32 = 64;

/// The distances between bodies a press is read at for the table of readings, in game units:
/// from bodies touching to well across a screen of [`GAME_WIDTH`], every few units.
const READ_FROM: i32 = 0;
const READ_TO: i32 = 320;
const READ_EVERY: usize = 4;

/// A rehearsal of `character` in runs of `slice` ticks.
fn rehearsed(character: &CharacterData, width: u32, slice: u32) -> MoveMeasurements {
    rehearsal_of(character, width, slice).into_measurements()
}

fn rehearsal_of(character: &CharacterData, width: u32, slice: u32) -> Rehearsal {
    let mut rehearsal = Rehearsal::new(character, width);
    while !rehearsal.advance(character, slice) {}
    rehearsal
}

/// How long a rehearsal of `character` takes until its buttons for unreached entries are all
/// pressed, its opening with it, run in slices of `slice` player-ticks, in milliseconds.
fn probe_milliseconds(character: &CharacterData, width: u32, slice: u32) -> f64 {
    let start = Instant::now();
    let mut rehearsal = Rehearsal::new(character, width);
    while rehearsal.measurements().probe.is_none() && !rehearsal.advance(character, slice) {}
    start.elapsed().as_secs_f64() * 1e3
}

/// `held` as letters: the directions as the player faces, then the buttons.
fn held_text(held: mugen_input::ButtonSet) -> String {
    let letters = [
        (PlayerButton::Up, "U"),
        (PlayerButton::Down, "D"),
        (PlayerButton::Left, "B"),
        (PlayerButton::Right, "F"),
        (PlayerButton::A, "a"),
        (PlayerButton::B, "b"),
        (PlayerButton::C, "c"),
        (PlayerButton::X, "x"),
        (PlayerButton::Y, "y"),
        (PlayerButton::Z, "z"),
        (PlayerButton::Start, "s"),
    ];
    let text: String = (letters.iter())
        .filter(|(button, _)| held.contains(*button))
        .map(|(_, letter)| *letter)
        .collect();
    if text.is_empty() {
        "N".to_string()
    } else {
        text
    }
}

fn frames_text(frames: &[RecipeFrame]) -> String {
    let frames: Vec<String> = (frames.iter())
        .map(|frame| format!("{}x{}", held_text(frame.held), frame.ticks))
        .collect();
    frames.join(" ")
}

/// What `ways` ask beside buttons, counted: made only in the air, power, nearness or
/// farness, own states, a hit first, no control.
fn asks_text(ways: &[MoveWay]) -> String {
    let count = |test: &dyn Fn(&MoveWay) -> bool| ways.iter().filter(|way| test(way)).count();
    format!(
        "air-only:{} power:{} distance:{} own-states:{} after-contact:{} no-control:{}",
        count(&|way| !way.state_types.contains(StateType::Standing) && way.state_types.contains(StateType::Air)),
        count(&|way| way.least_power > 0),
        count(&|way| way.opponent_within.is_some() || way.opponent_beyond.is_some()),
        count(&|way| way.allowed_count > 0 || way.refused_count > 0),
        count(&|way| way.after_contact),
        count(&|way| way.control == Some(false)),
    )
}

/// The `unreached` and `found` lines, and what pressing cost.
fn print_probe(as_read: &MoveCatalog, refined: &MoveCatalog, variants: &[ProbedVariant], wall: f64) {
    let measured = refined.measurements();
    let Some(report) = &measured.probe else {
        println!("# probe: none, {} unreached entries", as_read.unreached().len());
        return;
    };
    println!(
        "# probe: runs {} of {} presses {} ticks {} player-ticks {} of {PROBE_PLAYER_TICKS} wall-ms-with-the-opening {wall:.1}",
        report.runs_pressed, report.runs, report.presses, report.ticks, report.player_ticks
    );
    println!("#columns	unreached	index	state	in-state	controller	role	stance	ways	asks	outcome");
    for (index, entry) in as_read.unreached().iter().enumerate() {
        let outcome = report.entries.get(index).copied().unwrap_or_default();
        println!(
            "unreached	{index}	{}	{}	{}	{:?}	{:?}	{}	{}	{outcome:?}",
            entry.profile.state,
            entry.negative_state,
            entry.controller,
            entry.profile.role,
            entry.profile.stance,
            entry.profile.way_count,
            asks_text(as_read.ways_of_unreached(entry)),
        );
    }
    let first_found = refined.moves().len() - measured.probed.len();
    println!("#columns	found	index	state	role	frames	button-ticks	entries	ambiguous	ways	starts-held	outcome	variant");
    for (place, found) in measured.probed.iter().enumerate() {
        let index = (first_found + place) as u16;
        let profile = &refined.moves()[index as usize];
        let button_ticks: u32 = found.frames.iter().map(|frame| frame.ticks as u32).sum();
        let entries: Vec<String> = found.entries.iter().map(|from| from.entry.to_string()).collect();
        let starts_held = found
            .entries
            .iter()
            .all(|from| from.held_at_the_start == from.held_when_entered);
        let variant = variants
            .iter()
            .find(|variant| variant.move_index == index)
            .map_or(
                "-",
                |variant| if variant.measured_the_same { "same" } else { "different" },
            );
        println!(
            "found	{index}	{}	{:?}	{}	{button_ticks}	{}	{}	{}	{starts_held}	{:?}	{variant}",
            found.state,
            profile.role,
            frames_text(&found.frames),
            entries.join(","),
            found.entries.len() > 1,
            profile.way_count,
            measured.outcome_of(index),
        );
    }
    let count = |wanted: ProbedEntry| report.entries.iter().filter(|entry| **entry == wanted).count();
    println!(
        "# probe outcomes: unreached {} found {} one-side-only {} pressed-not-entered {} not-got-to {} unverified {} entered-by-a-control {} entered-where-no-way-held {} fails-after-walking-or-crouching {}; found moves {}",
        report.entries.len(),
        count(ProbedEntry::Found),
        count(ProbedEntry::OneSideOnly),
        count(ProbedEntry::PressedNotEntered),
        count(ProbedEntry::NotGotTo),
        count(ProbedEntry::Unverified),
        count(ProbedEntry::EnteredByAControl),
        count(ProbedEntry::EnteredWhereNoWayHeld),
        count(ProbedEntry::FailsAfterWalkingOrCrouching),
        measured.probed.len(),
    );
}

fn span_text(span: Option<DistanceSpan>) -> String {
    span.map_or_else(|| "-".to_string(), |span| format!("{}..{}", span.least, span.most))
}

/// A `witness` line for every reading of a press a rehearsal witnessed, and how many were
/// contradicted.
fn print_witnesses(witnesses: &[Witness]) {
    println!("#columns\twitness\tindex\tstate\tpredicted\tcame-out\tcontradicts\tbetween-bodies\tbetween-axes\tstate-at-the-end");
    for witness in witnesses {
        println!(
            "witness\t{}\t{}\t{:?}\t{}\t{}\t{}\t{}\t{}",
            witness.move_index,
            witness.state,
            witness.predicted,
            witness.came_out,
            witness.contradicts(),
            span_text(witness.between_bodies),
            span_text(witness.between_axes),
            witness.state_at_the_end
        );
    }
    let contradicted = witnesses.iter().filter(|witness| witness.contradicts()).count();
    println!(
        "# witnesses: {} read for sure, {contradicted} contradicted",
        witnesses.len()
    );
}

/// What each press on the ground reads as, got into its stance with full power, at every distance of
/// the table, against a copy of the character: how often its own move comes out, another
/// does, or nobody can tell; and of the other, how often the move that comes out is told,
/// and is one a player could weigh itself, a move of that state having come out where it was
/// rehearsed.
fn print_press_readings(catalog: &MoveCatalog, power: i32) {
    let measured = catalog.measurements();
    let edges = catalog.body_edges();
    let (mut readings, mut this_move, mut cant_tell, mut another, mut told, mut usable) = (0, 0, 0, 0, 0, 0);
    for (index, profile) in catalog.moves().iter().enumerate() {
        if profile.stance == Stance::Air {
            continue;
        }
        // Got into its stance first, as a rehearsal and a computer player press it.
        let crouched_before = profile.stance == Stance::Crouching;
        let stance = catalog.stance_at_the_button(profile, crouched_before, catalog.mobility().crouch_ticks, true);
        for bodies in (READ_FROM..=READ_TO).step_by(READ_EVERY) {
            let from = PressedFrom {
                state_type: profile.stance.state_type(),
                power,
                state: None,
                between_bodies: Some(DistanceSpan::at(bodies)),
                between_axes: edges.map(|edges| DistanceSpan::at(bodies + 2 * edges.front)),
            };
            readings += 1;
            match catalog.press_makes_from(index as u16, &from, stance) {
                PressOutcome::ThisMove => this_move += 1,
                PressOutcome::CantTell => cant_tell += 1,
                PressOutcome::AnotherMove { comes_out } => {
                    another += 1;
                    let Some(state) = comes_out else {
                        continue;
                    };
                    told += 1;
                    let came_out = |(other, candidate): &(usize, &mugen_characters::MoveProfile)| {
                        candidate.state == state && measured.outcome_of(*other as u16) == RehearsedMove::CameOut
                    };
                    usable += catalog.moves().iter().enumerate().any(|other| came_out(&other)) as u32;
                }
            }
        }
    }
    println!(
        "# press readings: {readings} (ground moves, bodies {READ_FROM}..{READ_TO} every {READ_EVERY}) this-move {this_move} cant-tell {cant_tell} another {another} told {told} usable {usable}"
    );
}

fn span(span: Option<HostileSpan>) -> String {
    span.map_or_else(
        || "-".to_string(),
        |span| {
            format!(
                "{}..{} front {}>{} top {} bottom {}",
                span.first_tick,
                span.last_tick,
                span.reach_at_first.front,
                span.reach_farthest.front,
                span.reach_farthest.top,
                span.reach_farthest.bottom
            )
        },
    )
}

fn known(attack: &AttackProfile) -> String {
    let known = attack.known;
    [
        (known.startup, 's'),
        (known.reach, 'r'),
        (known.duration, 'd'),
        (known.damage, 'h'),
        (known.guard, 'g'),
    ]
    .iter()
    .map(|(is_known, letter)| if *is_known { *letter } else { '-' })
    .collect()
}

fn numbers(attack: &AttackProfile) -> String {
    format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}",
        known(attack),
        attack.startup,
        attack.active,
        attack.duration,
        attack.reach.front,
        attack.damage,
        attack.projectile_speed
    )
}

fn jump(name: &str, arc: Option<JumpArc>) -> String {
    arc.map_or_else(
        || format!("{name} -"),
        |arc| {
            format!(
                "{name} take-off {} rise {} air {} peak {} travel {}",
                arc.take_off_ticks, arc.rise_ticks, arc.air_ticks, arc.peak_height, arc.travel
            )
        },
    )
}

fn flag(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "yes",
        Some(false) => "no",
        None => "-",
    }
}

/// How far, in game units, a thing's hitting area has to go up, down or back over its path for
/// the path to be said to rise, drop or return: about the margin a reach is judged with.
const PATH_SHAPE_MARGIN: i32 = 10;

/// Whether the path's things went higher, lower, or back, after their first stretch.
fn shape(path: &mugen_characters::ShotPath) -> String {
    let (mut rises, mut drops, mut returns) = (false, false, false);
    for (place, thing) in path.things().iter().enumerate() {
        let mut segments = path.segments().iter().filter(|segment| segment.thing as usize == place);
        let Some(first) = segments.next() else {
            continue;
        };
        let last = path
            .segments()
            .iter()
            .rfind(|segment| segment.thing as usize == place)
            .unwrap_or(first);
        for segment in path.segments().iter().filter(|segment| segment.thing as usize == place) {
            rises |= segment.bounds.top < first.bounds.top - PATH_SHAPE_MARGIN;
            drops |= segment.bounds.bottom > first.bounds.bottom + PATH_SHAPE_MARGIN;
        }
        returns |= last.bounds.front < thing.farthest_front - PATH_SHAPE_MARGIN;
    }
    let mut words: Vec<&str> = Vec::new();
    words.extend(rises.then_some("rises"));
    words.extend(drops.then_some("drops"));
    words.extend(returns.then_some("returns"));
    if words.is_empty() {
        "level".to_string()
    } else {
        words.join("+")
    }
}

/// A `path` line for each fired attack: where what it sent out went, or `-` for one that sent
/// nothing out a rehearsal followed.
fn print_paths(catalog: &mugen_characters::MoveCatalog) {
    println!(
        "# paths: {} kept, {} bytes each",
        catalog.measurements().paths.len(),
        std::mem::size_of::<mugen_characters::ShotPath>()
    );
    println!("#columns\tpath\tindex\tstate\tapplies\tcomplete\tthings\tends\tshape\tlaunch-height\tsegments");
    for (index, profile) in catalog.moves().iter().enumerate() {
        let Some(attack) = catalog.attack_of(profile) else {
            continue;
        };
        if !profile.role.attacks() || attack.kind != mugen_characters::AttackKind::Projectile {
            continue;
        }
        let Some((_, path)) = catalog.shot_path(attack.state) else {
            println!("path\t{index}\t{}\t-", profile.state);
            continue;
        };
        let ends: Vec<String> = (path.things().iter())
            .map(|thing| format!("{:?}{}", thing.end, if thing.is_helper { "(helper)" } else { "" }))
            .collect();
        let segments: Vec<String> = (path.segments().iter())
            .map(|segment| {
                let bounds = segment.bounds;
                format!(
                    "{}:{}..{} {}..{} {}..{}",
                    segment.thing,
                    segment.first_tick,
                    segment.last_tick,
                    bounds.back,
                    bounds.front,
                    bounds.top,
                    bounds.bottom
                )
            })
            .collect();
        println!(
            "path\t{index}\t{}\t{:?}\t{}\t{}{}\t{}\t{}\t{}\t{}",
            profile.state,
            path.applies,
            path.is_complete(),
            path.thing_count,
            if path.things_left_out { "+" } else { "" },
            ends.join(","),
            shape(path),
            path.launch_height,
            segments.join("; ")
        );
    }
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let checks_slices = arguments.iter().any(|argument| argument == "--slices");
    let mut plain = arguments.iter().filter(|argument| !argument.starts_with("--"));
    let (Some(game), Some(definition)) = (plain.next(), plain.next()) else {
        eprintln!("usage: move_rehearsal <game folder> <character .def> [width] [--slices]");
        std::process::exit(2);
    };
    let width: u32 = plain.next().map_or(GAME_WIDTH, |width| width.parse().expect("a width"));
    let text = CharacterText::read(&DiskFiles, &PathBuf::from(game), &PathBuf::from(definition))
        .expect("the character is there");
    let mut character = rehearsed_files::cataloged(text, width).expect("the character loads");
    let as_read = character.moves.clone();

    let held_before = peak_allocator::held_bytes();
    peak_allocator::start_peak();
    let start = Instant::now();
    let rehearsal = rehearsal_of(&character, width, u32::MAX);
    let witnesses = rehearsal.witnesses().to_vec();
    let variants = rehearsal.variants().to_vec();
    let measured = rehearsal.into_measurements();
    let wall = start.elapsed();
    let peak = peak_allocator::peak_bytes() - held_before;
    let probe_wall = probe_milliseconds(&character, width, PROBE_SLICE);

    println!(
        "# {} moves, digest as read {:016x}",
        as_read.moves().len(),
        as_read.digest()
    );
    let counters = measured.counters;
    println!(
        "# cost: ticks {} player-ticks {} of {} most-players {} wall-ms {:.1} peak-kib {} finished {} mode-player-ticks {} of {MODE_PLAYER_TICKS} mode-candidates {}",
        counters.ticks,
        counters.player_ticks,
        REHEARSAL_PLAYER_TICKS + MODE_PLAYER_TICKS,
        counters.most_players,
        wall.as_secs_f64() * 1e3,
        peak / BYTES_PER_KIBIBYTE,
        counters.finished,
        counters.mode_player_ticks,
        counters.mode_candidates
    );
    if checks_slices {
        let agree = SLICES
            .iter()
            .all(|slice| rehearsed(&character, width, *slice).digest() == measured.digest());
        println!("# slices of {SLICES:?} player-ticks agree: {agree}");
    }
    let mobility = measured.mobility;
    println!(
        "# mobility: walk {:?} back {:?} crouch {:?}; {}; {}; {}; {}",
        mobility.walk_forward,
        mobility.walk_back,
        mobility.crouch_ticks,
        jump("jump up", mobility.jump_up),
        jump("forward", mobility.jump_forward),
        jump("back", mobility.jump_back),
        jump("air jump", mobility.air_jump)
    );
    println!(
        "# life {}, measurements digest {:016x}",
        measured.life_maximum,
        measured.digest()
    );
    character.moves.take_measurements(measured);
    let refined = &character.moves;
    let measured = refined.measurements();
    println!("# digest rehearsed {:016x}", refined.digest());

    let mut attacking = 0;
    let mut known_before = 0;
    let mut known_after = 0;
    let mut unproven_before = 0;
    let mut unproven_after = 0;
    println!("#columns\tmove\tindex\tstate\trole\tstance\toutcome\tkind\tknown\tstartup\tactive\tduration\tfront\tdamage\tspeed\tknown-after\tstartup-after\tactive-after\tduration-after\tfront-after\tdamage-after\tspeed-after\tbody\tsent\tsent-speed\tcontrol-back\tends-forward\tends-height\tunhittable\tpower-cost\tpower-spent\thit-took\tguarded-standing\tguarded-crouching");
    for (index, (before, after)) in as_read.moves().iter().zip(refined.moves()).enumerate() {
        unproven_before += as_read.ways_of(before).iter().filter(|way| way.unproven).count();
        unproven_after += refined.ways_of(after).iter().filter(|way| way.unproven).count();
        let (Some(file), Some(now)) = (as_read.attack_of(before), refined.attack_of(after)) else {
            continue;
        };
        if !before.role.attacks() {
            continue;
        }
        attacking += 1;
        known_before += file.known.everything() as u32;
        known_after += now.known.everything() as u32;
        let seen = measured.attack_in_state(before.state);
        let of = |value: Option<String>| value.unwrap_or_else(|| "-".to_string());
        println!(
            "move\t{index}\t{}\t{:?}\t{:?}\t{:?}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            before.state,
            before.role,
            before.stance,
            measured.outcome_of(index as u16),
            file.kind,
            numbers(file),
            numbers(now),
            span(seen.and_then(|seen| seen.body)),
            span(seen.and_then(|seen| seen.sent)),
            of(seen.map(|seen| seen.sent_speed.to_string())),
            of(seen.and_then(|seen| seen.control_back).map(|ticks| ticks.to_string())),
            of(seen.map(|seen| seen.ends_forward.to_string())),
            of(seen.map(|seen| seen.ends_height.to_string())),
            of(seen.map(|seen| seen.unhittable_ticks.to_string())),
            before.power_cost,
            of(seen.map(|seen| seen.power_spent.to_string())),
            of(seen.and_then(|seen| seen.damage).map(|damage| damage.to_string())),
            flag(seen.and_then(|seen| seen.guarded_standing)),
            flag(seen.and_then(|seen| seen.guarded_crouching)),
        );
    }
    println!("#columns\tmovement\tindex\tstate\trole\toutcome\tticks\ttravel\tair-ticks\tshows-attack\tfalls-through");
    for (index, profile) in refined.moves().iter().enumerate() {
        if profile.role.attacks() {
            continue;
        }
        let movement = measured.movement_of(index as u16);
        let of = |value: Option<String>| value.unwrap_or_else(|| "-".to_string());
        println!(
            "movement\t{index}\t{}\t{:?}\t{:?}\t{}\t{}\t{}\t{}\t{}",
            profile.state,
            profile.role,
            measured.outcome_of(index as u16),
            of(movement
                .and_then(|movement| movement.ticks)
                .map(|ticks| ticks.to_string())),
            of(movement.map(|movement| movement.travel.to_string())),
            of(movement.map(|movement| movement.air_ticks.to_string())),
            of(movement.map(|movement| movement.shows_attack.to_string())),
            of(movement.map(|movement| movement.falls_through_the_floor.to_string())),
        );
    }
    print_paths(refined);
    mode_report::print_modes(refined);
    print_witnesses(&witnesses);
    print_probe(&as_read, refined, &variants, probe_wall);
    print_press_readings(refined, character.constants.power);
    let outcomes = |wanted: mugen_characters::RehearsedMove| {
        let attacks = refined
            .moves()
            .iter()
            .enumerate()
            .filter(|(_, profile)| profile.role.attacks());
        attacks
            .filter(|(index, _)| measured.outcome_of(*index as u16) == wanted)
            .count()
    };
    use mugen_characters::RehearsedMove::{CameOut, DidNotComeOut, FollowsAnother, NotReached, SharesAState};
    println!(
        "# coverage: attacking {attacking} fully-known-before {known_before} fully-known-after {known_after} came-out {} did-not-come-out {} follows-another {} shares-a-state {} not-reached {} unproven-ways-before {unproven_before} unproven-ways-after {unproven_after}",
        outcomes(CameOut),
        outcomes(DidNotComeOut),
        outcomes(FollowsAnother),
        outcomes(SharesAState),
        outcomes(NotReached),
    );
}
