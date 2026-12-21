//! What roster mode prints: for each character at a run of places on a game's roster, what its
//! move catalog gives a loop player, so that the characters a held-out matchup is made of can
//! be chosen by what their catalogs hold, and those that are slow to read or that the catalog
//! reads poorly left out. Characters are named by their place, never by a name of the game's.

use std::io::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use mugen_characters::{AttackKind, MoveCatalog, MoveRole};

use crate::fight_files::{CharacterText, DiskFiles};
use crate::rehearsed_files::cataloged;
use crate::roster::definition_at;
use crate::simple_loops::{loops_of, LoopFamily, MoveKind, Representatives};

/// The kinds of move a loop is made of, as roster mode names them.
const KINDS: [(MoveKind, &str); 9] = [
    (MoveKind::QuickLow, "quick-low"),
    (MoveKind::Sweep, "sweep"),
    (MoveKind::Poke, "poke"),
    (MoveKind::Jab, "jab"),
    (MoveKind::Overhead, "overhead"),
    (MoveKind::Special, "special"),
    (MoveKind::Projectile, "projectile"),
    (MoveKind::AntiAir, "anti-air"),
    (MoveKind::Throw, "throw"),
];

/// Prints a line for each place from the first of `places` to the last, `threads` read at once,
/// each as soon as it is read: a character slow to read shows by coming last, or not at all
/// before the run is stopped.
pub fn print_roster(game: &Path, places: [usize; 2], game_width: u32, threads: usize) {
    let [first, last] = places;
    let next = AtomicUsize::new(first);
    println!(
        "#columns\tplace\tseconds to read and catalog\tseconds to rehearse\tmoves\tattacks by kind\troles\t\
         unread\tloop moves\tloops by family"
    );
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            scope.spawn(|| loop {
                let place = next.fetch_add(1, Ordering::Relaxed);
                if place > last {
                    break;
                }
                let line = catch_unwind(AssertUnwindSafe(|| line_of(game, place, game_width)))
                    .unwrap_or_else(|_| format!("@{place}\tpanicked while it was read"));
                let mut out = std::io::stdout().lock();
                let _ = writeln!(out, "{line}");
                let _ = out.flush();
            });
        }
    });
}

/// The line of the character at `place`.
fn line_of(game: &Path, place: usize, game_width: u32) -> String {
    let definition = match definition_at(game, place) {
        Ok(definition) => definition,
        Err(_) => return format!("@{place}\tnot found"),
    };
    let started = Instant::now();
    let read = CharacterText::read(&DiskFiles, game, &definition).and_then(|text| cataloged(text, game_width));
    let mut data = match read {
        Ok(data) => data,
        Err(_) => return format!("@{place}\tdoesn't load"),
    };
    let read_seconds = started.elapsed().as_secs_f64();
    let started = Instant::now();
    mugen_ai::rehearse_moves(&mut data, game_width);
    let rehearsal_seconds = started.elapsed().as_secs_f64();
    let catalog = &data.moves;
    let representatives = Representatives::of(catalog);
    let loops = loops_of(&representatives);
    let families: Vec<String> = LoopFamily::ALL
        .iter()
        .map(|family| {
            let made = loops.iter().filter(|made| made.family == *family).count();
            format!("{} {made}", family.name())
        })
        .collect();
    let moves: Vec<&str> = KINDS
        .iter()
        .filter(|(kind, _)| representatives.of_kind(*kind).is_some())
        .map(|(_, name)| *name)
        .chain(representatives.air_move.map(|_| "air-move"))
        .collect();
    let coverage = catalog.coverage();
    format!(
        "@{place}\t{:.2}\t{:.2}\t{}\t{}\t{}\ttransitions {} unknown destinations {} without recipe {} unproven ways {} asking who plays {}\t{}\t{}",
        read_seconds,
        rehearsal_seconds,
        catalog.moves().len(),
        attacks_by_kind(catalog),
        roles(catalog),
        coverage.command_transitions,
        coverage.unknown_destinations,
        coverage.without_recipe,
        coverage.unproven_ways,
        coverage.controllers_asking_who_plays,
        moves.join(","),
        families.join(", "),
    )
}

/// How many of the catalog's moves attack, by what they are: strikes, throws, and things fired
/// or helpers that hit.
fn attacks_by_kind(catalog: &MoveCatalog) -> String {
    let count = |kind: AttackKind| {
        (catalog.moves().iter())
            .filter(|profile| catalog.attack_of(profile).is_some_and(|attack| attack.kind == kind))
            .count()
    };
    format!(
        "strikes {} throws {} fired {}",
        count(AttackKind::Strike),
        count(AttackKind::Throw),
        count(AttackKind::Projectile)
    )
}

/// How many of the catalog's moves are of each role that matters to a loop.
fn roles(catalog: &MoveCatalog) -> String {
    let count = |role: MoveRole| catalog.moves().iter().filter(|profile| profile.role == role).count();
    format!(
        "low {} overhead {} air {} throw {} projectile {} special {} super {}",
        count(MoveRole::Low),
        count(MoveRole::Overhead),
        count(MoveRole::AirAttack),
        count(MoveRole::Throw),
        count(MoveRole::Projectile),
        count(MoveRole::Special),
        count(MoveRole::Super)
    )
}
