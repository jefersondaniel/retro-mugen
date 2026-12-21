//! Measures every finishing window a game's characters' commands propose, as a rehearsal does
//! after the rest ([`WindowMeasurement`]), and prints what was measured and what it cost: the
//! player-ticks and the desktop time it adds to each character's rehearsal.
//!
//! ```text
//! cargo run --release -p mugen-ai --example measured_windows -- <game folder> [--width 640] [--slices] [--skip <place>,<place>...]
//! ```
//!
//! Every `.def` under the game's `chars` folder that reads as a character is measured, and
//! printed as its place in that walk and its catalog's digest, never by its name or its folder,
//! so that the output can be kept. Each is rehearsed first, and its windows are measured on the
//! catalog as it will be, as a game's worker does. `--slices` measures again in steps of one and
//! of seven player-ticks and says whether all three came to the same. `--skip` leaves out the
//! characters at those places, whose catalogs never finish building.

#[path = "../../mugen-fight/examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;

use std::path::{Path, PathBuf};
use std::time::Instant;

use mugen_ai::{FinisherKind, FinisherRun, HeldRun, Rehearsal, WindowMeasurement, WindowReport};
use mugen_characters::{CharacterData, MoveCatalog, MoveCatalogInput};

use fight_files::{CharacterText, DiskFiles};

/// The width a game is read for when none is given.
const GAME_WIDTH: u32 = 640;
const MILLISECONDS_PER_SECOND: f64 = 1e3;
/// The steps measured again with `--slices`.
const SLICES: [u32; 2] = [1, 7];

/// Every `.def` under `folder`, in the order of their paths.
fn definitions_under(folder: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            definitions_under(&path, found);
        } else if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("def"))
        {
            found.push(path);
        }
    }
}

fn run_text(run: &HeldRun) -> String {
    let seen = |seen: Option<mugen_ai::SeenAt>| seen.map_or("-".to_string(), |seen| format!("{}", seen.tick));
    format!(
        "{} | control back {} | left it {} | death {} | ticks {} player-ticks {}",
        run.end_word(),
        seen(run.control_back),
        seen(run.left),
        seen(run.death),
        run.ticks,
        run.player_ticks,
    )
}

fn finisher_text(report: &WindowReport, finisher: &FinisherRun) -> String {
    format!(
        "move {} way {}{} from {:?} (bodies {:.1}, axes {:.1} apart): {:?}, came out {} | then {}",
        finisher.move_index,
        finisher.way,
        if finisher.at_the_far_edge {
            " at the far edge"
        } else {
            ""
        },
        finisher.placement,
        finisher.body_distance,
        finisher.axes_distance,
        report.kind_of(finisher),
        finisher
            .came_out
            .map_or("no".to_string(), |tick| format!("at tick {tick}")),
        run_text(&finisher.run),
    )
}

fn print_report(report: &WindowReport) {
    println!(
        "  candidates {} | stood ready {} | windows {} | finishers tried {}, came out {}",
        report.candidates.len(),
        report.stood_ready,
        report.measured_windows().count(),
        report.finishers.len(),
        report.finishers.iter().filter(|tried| tried.came_out.is_some()).count(),
    );
    for run in &report.windows {
        let window = if run.is_a_window(report.rest_state) {
            "  => WINDOW"
        } else {
            ""
        };
        println!("    candidate left alone: {}{window}", run_text(run));
    }
    for control in &report.controls {
        println!("    control from {:?}: {}", control.placement, run_text(&control.run));
    }
    for finisher in &report.finishers {
        println!("    finisher: {}", finisher_text(report, finisher));
    }
    if report.left_out > 0 || report.given_up > 0 {
        println!(
            "    left out: {} ways untried, {} runs given up, within {} trials and {} player-ticks",
            report.left_out,
            report.given_up,
            mugen_ai::MOST_FINISHER_TRIALS,
            mugen_ai::MOST_WINDOW_PLAYER_TICKS
        );
    }
}

/// What a whole game came to.
#[derive(Default)]
struct Totals {
    characters: u32,
    skipped: u32,
    with_candidates: u32,
    with_a_window: u32,
    windows: u32,
    finishers_tried: u32,
    finishers_out: u32,
    /// The ways tried by what they came to: killing, ending the window otherwise, changing
    /// nothing; and those left out or given up.
    kills: u32,
    ends_it_otherwise: u32,
    changes_nothing: u32,
    left_out: u32,
    given_up: u32,
    /// The characters with ways left out.
    with_ways_left_out: u32,
    /// The controls run, and what they spent.
    controls: u32,
    control_ticks: u32,
    /// The finishers kept, by where they were measured to work: from where the two stood, or
    /// only nearer.
    from_the_start: u32,
    only_nearer: u32,
    /// Ways kept from the middle of their band, by what their far edge came to: killed there
    /// too, came out and fell short, didn't come out, left out for the budget.
    far_edge_kills: u32,
    far_edge_short: u32,
    far_edge_never_came_out: u32,
    far_edges_left_out: u32,
    most_trials: (usize, usize),
    character_ticks: Vec<u32>,
    most: (u32, usize),
    most_wall: (f64, usize),
    rehearsal_wall: Vec<f64>,
    window_wall: Vec<f64>,
}

fn median<T: Copy + PartialOrd + Default>(values: &mut [T]) -> T {
    values.sort_by(|one, two| one.partial_cmp(two).unwrap_or(std::cmp::Ordering::Equal));
    values.get(values.len() / 2).copied().unwrap_or_default()
}

/// The catalog `data`'s worker would measure windows on: its rehearsal's, as it will be.
fn rehearsed_catalog(data: &CharacterData, width: u32) -> MoveCatalog {
    let mut rehearsal = Rehearsal::new(data, width);
    while !rehearsal.advance(data, u32::MAX) {}
    rehearsal.catalog_as_it_will_be(data)
}

fn main() {
    let mut arguments = std::env::args().skip(1);
    let Some(game) = arguments.next() else {
        eprintln!("usage: measured_windows <game folder> [--width 640] [--slices] [--skip <place>,<place>...]");
        std::process::exit(2);
    };
    let arguments: Vec<String> = arguments.collect();
    let width = (arguments.iter().position(|argument| argument == "--width"))
        .and_then(|place| arguments.get(place + 1))
        .and_then(|value| value.parse().ok())
        .unwrap_or(GAME_WIDTH);
    let slices = arguments.iter().any(|argument| argument == "--slices");
    let skip: Vec<usize> = (arguments.iter().position(|argument| argument == "--skip"))
        .and_then(|place| arguments.get(place + 1))
        .map(|list| list.split(',').filter_map(|place| place.parse().ok()).collect())
        .unwrap_or_default();
    let game = PathBuf::from(game);
    let mut definitions = Vec::new();
    definitions_under(&game.join("chars"), &mut definitions);
    let mut totals = Totals::default();
    for (place, definition) in definitions.iter().enumerate() {
        if skip.contains(&place) {
            println!("character {place} left out: its catalog doesn't finish building");
            continue;
        }
        let Ok(text) = CharacterText::read(&DiskFiles, &game, definition) else {
            totals.skipped += 1;
            continue;
        };
        let Ok(mut data) = text.compile(width) else {
            totals.skipped += 1;
            continue;
        };
        let input = MoveCatalogInput::of(&mut data, width);
        data.moves = MoveCatalog::build(&input);
        totals.characters += 1;
        println!("character {place} digest {:016x}", data.moves.digest());
        let started = Instant::now();
        let catalog = rehearsed_catalog(&data, width);
        let rehearsal_wall = started.elapsed().as_secs_f64() * MILLISECONDS_PER_SECOND;
        let started = Instant::now();
        let mut measurement = WindowMeasurement::new(&data, &catalog, width);
        measurement.run_to_the_end(&data, &catalog);
        let wall = started.elapsed().as_secs_f64() * MILLISECONDS_PER_SECOND;
        let report = measurement.report().clone();
        totals.rehearsal_wall.push(rehearsal_wall);
        if report.candidates.is_empty() {
            println!("  no candidates: nothing measured ({wall:.3} ms; the rehearsal {rehearsal_wall:.1} ms)");
            continue;
        }
        print_report(&report);
        let facts = measurement.into_facts();
        println!(
            "  kept: {} windows, {} finishers, {} bytes encoded",
            facts.windows.len(),
            facts.finishers.len(),
            postcard::to_allocvec(&facts).map_or(0, |bytes| bytes.len())
        );
        let spent = report.spent();
        println!(
            "  cost: {spent} player-ticks in {} fights, {wall:.1} ms, beside {rehearsal_wall:.1} ms of the rest of its rehearsal",
            report.fights_started
        );
        if slices {
            let same = SLICES.iter().all(|slice| {
                let mut sliced = WindowMeasurement::new(&data, &catalog, width);
                while !sliced.advance(&data, &catalog, *slice) {}
                sliced.report() == &report
            });
            println!(
                "  in steps of {SLICES:?} player-ticks: {}",
                if same { "the same" } else { "DIFFERENT" }
            );
        }
        let windows = report.measured_windows().count() as u32;
        totals.with_candidates += 1;
        totals.with_a_window += (windows > 0) as u32;
        totals.windows += windows;
        // The first trials of ways, as before far edges were tried; the far edges apart.
        let first_trials: Vec<&FinisherRun> = report.finishers.iter().filter(|tried| !tried.at_the_far_edge).collect();
        totals.finishers_tried += first_trials.len() as u32;
        totals.finishers_out += first_trials.iter().filter(|tried| tried.came_out.is_some()).count() as u32;
        totals.far_edges_left_out += report.far_edges_left_out;
        for tried in report.finishers.iter().filter(|tried| tried.at_the_far_edge) {
            match (tried.came_out, report.kind_of(tried)) {
                (None, _) => totals.far_edge_never_came_out += 1,
                (Some(_), FinisherKind::Kills) => totals.far_edge_kills += 1,
                (Some(_), _) => totals.far_edge_short += 1,
            }
        }
        for tried in &first_trials {
            match report.kind_of(tried) {
                FinisherKind::Kills => totals.kills += 1,
                FinisherKind::EndsItOtherwise => totals.ends_it_otherwise += 1,
                FinisherKind::ChangesNothing => totals.changes_nothing += 1,
                FinisherKind::NeverCameOut => {}
            }
        }
        totals.left_out += report.left_out;
        totals.given_up += report.given_up;
        totals.with_ways_left_out += (report.left_out > 0) as u32;
        totals.controls += report.controls.len() as u32;
        totals.control_ticks += report
            .controls
            .iter()
            .map(|control| control.run.player_ticks)
            .sum::<u32>();
        for tried in first_trials
            .iter()
            .filter(|tried| report.changed(tried) && tried.came_out.is_some())
        {
            if tried.placement == mugen_ai::Placement::WhereTheyStarted {
                totals.from_the_start += 1;
            } else {
                totals.only_nearer += 1;
            }
        }
        if report.finishers.len() > totals.most_trials.0 {
            totals.most_trials = (report.finishers.len(), place);
        }
        totals.character_ticks.push(spent);
        totals.window_wall.push(wall);
        if spent > totals.most.0 {
            totals.most = (spent, place);
        }
        if wall > totals.most_wall.0 {
            totals.most_wall = (wall, place);
        }
    }
    println!(
        "== game: {} characters, {} .def files not read as characters; {} with candidates, {} with a window ({} windows)",
        totals.characters, totals.skipped, totals.with_candidates, totals.with_a_window, totals.windows
    );
    println!(
        "  finishers tried {}, came out {}: kill {}, end the window otherwise {}, change nothing {}; left out {}, given up {}",
        totals.finishers_tried,
        totals.finishers_out,
        totals.kills,
        totals.ends_it_otherwise,
        totals.changes_nothing,
        totals.left_out,
        totals.given_up
    );
    println!(
        "  kept, by where they work: from where the two stood {}, only from nearer {}; characters with ways left out {}",
        totals.from_the_start, totals.only_nearer, totals.with_ways_left_out
    );
    println!(
        "  far edges of band ways that killed: kill there too {}, fall short {}, didn't come out {}, left out {}",
        totals.far_edge_kills, totals.far_edge_short, totals.far_edge_never_came_out, totals.far_edges_left_out
    );
    println!(
        "  controls from a placement of their own: {}, {} player-ticks",
        totals.controls, totals.control_ticks
    );
    println!(
        "  most ways tried by one character: {} (character {}), of {} allowed",
        totals.most_trials.0,
        totals.most_trials.1,
        mugen_ai::MOST_FINISHER_TRIALS
    );
    println!(
        "  player-ticks of a character with candidates: median {}, most {} (character {})",
        median(&mut totals.character_ticks),
        totals.most.0,
        totals.most.1
    );
    println!(
        "  desktop time of its windows: median {:.1} ms, most {:.1} ms (character {}); of the rest of a rehearsal, median {:.1} ms",
        median(&mut totals.window_wall),
        totals.most_wall.0,
        totals.most_wall.1,
        median(&mut totals.rehearsal_wall)
    );
}
