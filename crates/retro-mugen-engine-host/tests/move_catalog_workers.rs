//! The game's jobs on the engine's workers: what comes back is the same however many workers
//! there are and wherever they run, a job that was let go of is let go of by its worker, and
//! where workers don't run in the background nothing is worked out at all, the game being
//! told why.
//!
//! Workers run here on threads, as the game has them on a desktop or a phone, and inline, on
//! the calling thread with every message encoded as a browser's is.

#[path = "../../mugen-fight/tests/support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use std::sync::Arc;
use std::time::Duration;

use engine::{WorkerRegistry, Workers};
use mugen_characters::{CharacterData, MoveCatalog, MoveCatalogInput};
use retro_mugen_engine_host::move_catalogs::{MoveCatalogCourier, MoveCatalogWorker, WorkersWanted, WORKER_COUNT};
use retro_mugen_game::{BackgroundJob, JobUnderWay, LoadError, MoveCatalogDesk, Rehearsed, WorkedOut};

use synthetic_fight::{character_with, GAME_WIDTH};

const MOST_FRAMES: u32 = 2000;
/// A frame of these tests' game: long enough for a thread to get somewhere.
const FRAME: Duration = Duration::from_millis(1);
const BUTTONS: [&str; 6] = ["x", "y", "z", "a", "b", "c"];
/// What comes before a button in the commands of the test's character: nothing, and two motions.
const MOTIONS: [&str; 3] = ["", "D, ", "F, "];
const FIRST_ATTACK_STATE: usize = 200;
/// How long a motion's command gives its steps, in ticks.
const MOTION_TIME: u32 = 15;
/// A finishing move on a motion of its own, asked for while the opponent is in a state of its own
/// that holds it until it dies: a finishing window, which the rehearsal measures last. The move
/// takes what life is left at once, so it changes how the window ends.
const FINISHER: &str = "\
[Command]
name = \"finisher\"
command = B, x
time = 15
";
const FINISHER_ENTRY: &str = "\
[State -1, finisher]
type = ChangeState
value = 3000
triggerall = command = \"finisher\"
triggerall = p2stateno = 7010
trigger1 = statetype = S
trigger1 = ctrl
";
const FINISHER_STATES: &str = "\
[Statedef 3000]
type = S
movetype = A
physics = S
ctrl = 0
anim = 200
[State 3000, takes it all]
type = HitDef
trigger1 = Time = 0
attr = S, NA
hitflag = MAFD
damage = 9999, 0
pausetime = 0, 0
ground.hittime = 20
[State 3000, end]
type = ChangeState
trigger1 = Time = 60
value = 0
ctrl = 1
[Statedef 7010]
type = S
movetype = H
physics = S
ctrl = 0
anim = 0
[State 7010, held]
type = LifeSet
trigger1 = Time = 0
value = 2
[State 7010, time is up]
type = ChangeState
trigger1 = Time = 150
value = 7011
[Statedef 7011]
type = S
movetype = H
physics = S
ctrl = 0
[State 7011, dies]
type = LifeAdd
trigger1 = Time = 20
value = -9999
";

const ACTIONS: &str = "\
[Begin Action 0]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 200]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 4
Clsn1: 1
 Clsn1[0] = 10, -40, 50, -30
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 3
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
";

fn input(game_width: u32) -> MoveCatalogInput {
    MoveCatalogInput {
        commands: Default::default(),
        analysis: Default::default(),
        actions: Vec::new(),
        scale: 1.0,
        game_width,
        body_height: 60,
        body_edges: None,
    }
}

/// A character with an attack on each button and on two motions that end in it, and a finishing
/// move in a window of its own, with the catalog its files give: enough for a rehearsal of many
/// steps.
fn fighter() -> Arc<CharacterData> {
    let mut commands = String::from(FINISHER);
    let mut entries = format!("[Statedef -1]\n{FINISHER_ENTRY}");
    let mut states = String::from(FINISHER_STATES);
    // The motions come first in the state that enters moves, as a character's files write
    // them: a plain button would otherwise take their place.
    for (motion_index, motion) in MOTIONS.iter().enumerate().rev() {
        for (button_index, button) in BUTTONS.iter().enumerate() {
            let state = FIRST_ATTACK_STATE + motion_index * BUTTONS.len() + button_index;
            let name = format!("{motion_index}{button}");
            commands += &format!("[Command]\nname = \"{name}\"\ncommand = {motion}{button}\ntime = {MOTION_TIME}\n");
            entries += &format!(
                "[State -1, {name}]\ntype = ChangeState\nvalue = {state}\ntriggerall = command = \"{name}\"\n\
                 trigger1 = statetype = S\ntrigger1 = ctrl\n"
            );
            states += &format!(
                "[Statedef {state}]\ntype = S\nmovetype = A\nphysics = S\nctrl = 0\nanim = 200\n\
                 [State {state}, hit]\ntype = HitDef\ntrigger1 = Time = 0\nattr = S, NA\ndamage = 30\n\
                 pausetime = 0,0\nground.hittime = 5\n\
                 [State {state}, end]\ntype = ChangeState\ntrigger1 = Time = 40\nvalue = 0\nctrl = 1\n"
            );
        }
    }
    let mut character = character_with(&(commands + &entries), &states, ACTIONS);
    character.catalog_moves(GAME_WIDTH);
    Arc::new(character)
}

fn registry() -> WorkerRegistry {
    let mut registry = WorkerRegistry::new();
    registry.add::<MoveCatalogWorker>();
    registry
}

fn inline_workers() -> Workers {
    Workers::inline(registry())
}

fn thread_workers() -> Workers {
    let registry = registry().validated().unwrap();
    Workers::new(
        Arc::clone(&registry),
        Box::new(engine::host::ThreadExecutor::new(registry)),
    )
}

/// Frames of a game until `done`, as a host runs them: the workers' replies are collected,
/// then the courier carries. How many frames it took.
fn frames_until(
    workers: &mut Workers,
    courier: &mut MoveCatalogCourier,
    desk: &mut MoveCatalogDesk,
    mut done: impl FnMut(&mut MoveCatalogDesk) -> bool,
) -> u32 {
    for frame in 0..MOST_FRAMES {
        workers.pump();
        courier.update(desk, workers);
        if done(desk) {
            return frame;
        }
        std::thread::sleep(FRAME);
    }
    panic!("it never came back");
}

/// The rehearsal of `character` as a desk asks for it, taken from the desk as a host takes it.
fn rehearsal_job(character: &Arc<CharacterData>) -> BackgroundJob {
    let mut desk = MoveCatalogDesk::default();
    desk.ask_for_rehearsal(Arc::clone(character), GAME_WIDTH);
    desk.take_job().expect("just asked for")
}

/// What a rehearsal of `character` measures, with its jump-ins and landings, done on the spot,
/// and how many steps it is.
fn rehearsed_here(character: &Arc<CharacterData>) -> (Rehearsed, u32) {
    let mut job = JobUnderWay::begin(rehearsal_job(character));
    let mut steps = 1;
    loop {
        if let Some(result) = job.step() {
            let WorkedOut::Rehearsal(measured) = result.worked_out else {
                panic!("a rehearsal measures");
            };
            return (measured, steps);
        }
        steps += 1;
    }
}

/// The digests of the catalogs of two games, and what a character's rehearsal came to, carried
/// by `worker_count` workers of `workers`.
fn carried(mut workers: Workers, wanted: WorkersWanted, worker_count: usize) -> (Vec<u64>, Rehearsed) {
    let mut desk = MoveCatalogDesk::default();
    let mut courier = MoveCatalogCourier::new(wanted, worker_count);
    let character = fighter();
    let rehearsal_tag = desk.ask_for_rehearsal(Arc::clone(&character), GAME_WIDTH);
    let catalog_tags = [320, 640].map(|width| desk.ask_for_catalog(input(width)));
    let mut catalogs = [None, None];
    let mut measured = None;
    frames_until(&mut workers, &mut courier, &mut desk, |desk| {
        for (catalog, tag) in catalogs.iter_mut().zip(catalog_tags) {
            if catalog.is_none() {
                *catalog = desk.take_catalog(tag).unwrap();
            }
        }
        if measured.is_none() {
            measured = desk.take_rehearsed(rehearsal_tag).unwrap();
        }
        catalogs.iter().all(Option::is_some) && measured.is_some()
    });
    assert_eq!(desk.counters.catalogs, 2);
    assert_eq!(desk.counters.rehearsed, 1);
    assert_eq!(desk.counters.dropped + desk.counters.failed, 0);
    assert_eq!(
        Arc::strong_count(&character),
        1,
        "the worker let go of the character before it answered"
    );
    let digests = catalogs.into_iter().map(|catalog| catalog.unwrap().digest()).collect();
    (digests, measured.unwrap())
}

#[test]
fn what_the_workers_bring_back_is_the_same_however_many_they_are_and_wherever_they_run() {
    let expected_catalogs: Vec<u64> = [320, 640]
        .iter()
        .map(|width| MoveCatalog::build(&input(*width)).digest())
        .collect();
    let (expected_rehearsal, steps) = rehearsed_here(&fighter());
    assert!(steps > 2, "a rehearsal of several steps: {steps}");
    assert!(expected_rehearsal.measurements.counters.finished);
    assert!(expected_rehearsal.jump_ins.rehearsed && expected_rehearsal.landing.rehearsed);
    let windows = &expected_rehearsal.measurements.finishing_windows;
    assert_eq!(
        windows.windows.len(),
        1,
        "the finishing window is measured: {windows:?}"
    );
    assert_eq!(windows.finishers.len(), 1, "and its finisher came out: {windows:?}");
    let expected = (expected_catalogs, expected_rehearsal);
    for worker_count in [1, 2, 3] {
        let inline = carried(inline_workers(), WorkersWanted::Anywhere, worker_count);
        assert_eq!(inline, expected, "inline, {worker_count} workers");
        let threads = carried(thread_workers(), WorkersWanted::InTheBackground, worker_count);
        assert_eq!(threads, expected, "on threads, {worker_count} workers");
    }
}

#[test]
fn where_workers_dont_run_in_the_background_nothing_is_worked_out_and_the_game_is_told() {
    // Inline workers run on the calling thread, as a browser's do that can't start a Web
    // Worker.
    let mut workers = inline_workers();
    let mut desk = MoveCatalogDesk::default();
    let mut courier = MoveCatalogCourier::new(WorkersWanted::InTheBackground, WORKER_COUNT);
    let tag = desk.ask_for_catalog(input(320));
    for _ in 0..3 {
        workers.pump();
        courier.update(&mut desk, &mut workers);
    }
    assert_eq!(workers.running(), 0, "no worker was started");
    assert!(desk.closed_because().is_some());
    assert!(matches!(
        desk.take_catalog(tag),
        Err(LoadError::NoBackgroundWork { .. })
    ));
    assert_eq!(desk.counters, Default::default(), "nothing was worked out anywhere");
}

#[test]
fn a_host_that_cannot_start_a_worker_is_told_of_too() {
    // Nothing was registered, so the worker can't start.
    let mut workers = Workers::inline(WorkerRegistry::new());
    let mut desk = MoveCatalogDesk::default();
    let mut courier = MoveCatalogCourier::new(WorkersWanted::Anywhere, WORKER_COUNT);
    let tag = desk.ask_for_catalog(input(320));
    workers.pump();
    courier.update(&mut desk, &mut workers);
    let Err(LoadError::NoBackgroundWork { reason }) = desk.take_catalog(tag) else {
        panic!("the game is told");
    };
    assert!(reason.contains("couldn't start"), "{reason}");
    assert_eq!(desk.counters, Default::default());
}

#[test]
fn a_job_that_was_let_go_of_is_let_go_of_by_its_worker_between_two_steps() {
    let character = fighter();
    let (_, steps) = rehearsed_here(&character);
    assert!(
        steps > 4,
        "a rehearsal of more steps than the frames below give it: {steps}"
    );
    let mut workers = inline_workers();
    let mut desk = MoveCatalogDesk::default();
    let mut courier = MoveCatalogCourier::new(WorkersWanted::Anywhere, 1);
    desk.ask_for_rehearsal(Arc::clone(&character), GAME_WIDTH);
    // The worker takes the rehearsal up and does its first steps.
    for _ in 0..2 {
        workers.pump();
        courier.update(&mut desk, &mut workers);
    }
    assert_eq!(Arc::strong_count(&character), 1, "it crossed as bytes");
    // The fight is left, and another asks for a catalog.
    desk.let_go();
    let tag = desk.ask_for_catalog(input(640));
    let frames = frames_until(&mut workers, &mut courier, &mut desk, |desk| {
        desk.take_catalog(tag).unwrap().is_some()
    });
    assert!(frames <= 2, "the next job waited for the rehearsal: {frames} frames");
    for _ in 0..steps {
        workers.pump();
        courier.update(&mut desk, &mut workers);
    }
    assert_eq!(desk.counters.rehearsed, 0, "the rehearsal never ended");
    assert_eq!(desk.counters.dropped, 0, "nor answered");
    assert_eq!(desk.counters.catalogs, 1);
}

#[test]
fn a_job_let_go_of_with_none_after_it_is_let_go_of_by_its_worker_too() {
    let character = fighter();
    let (_, steps) = rehearsed_here(&character);
    assert!(
        steps > 4,
        "a rehearsal of more steps than a worker is sent ahead: {steps}"
    );
    // On threads, where the worker shares the character with the game.
    let mut workers = thread_workers();
    let mut desk = MoveCatalogDesk::default();
    let mut courier = MoveCatalogCourier::new(WorkersWanted::InTheBackground, 1);
    desk.ask_for_rehearsal(Arc::clone(&character), GAME_WIDTH);
    workers.pump();
    courier.update(&mut desk, &mut workers);
    assert_eq!(
        Arc::strong_count(&character),
        2,
        "the worker has it, and nothing was copied"
    );
    desk.let_go();
    frames_until(&mut workers, &mut courier, &mut desk, |_| {
        Arc::strong_count(&character) == 1
    });
    for _ in 0..steps {
        workers.pump();
        courier.update(&mut desk, &mut workers);
        std::thread::sleep(FRAME);
    }
    assert_eq!(desk.counters.rehearsed, 0, "the rehearsal never ended");
    assert_eq!(desk.outstanding(), 0);
}

#[test]
fn a_worker_that_failed_tells_whoever_waits_for_its_job_and_is_started_again() {
    let mut workers = inline_workers();
    let mut desk = MoveCatalogDesk::default();
    let mut courier = MoveCatalogCourier::new(WorkersWanted::Anywhere, 1);
    let lost = desk.ask_for_rehearsal(fighter(), GAME_WIDTH);
    workers.pump();
    courier.update(&mut desk, &mut workers);
    assert!(desk.waits_for(lost), "the worker has the job");
    // The engine stops the worker with the job in hand, as it stops one that panicked.
    workers.shutdown(Duration::ZERO);
    workers.pump();
    courier.update(&mut desk, &mut workers);
    assert!(matches!(
        desk.take_rehearsed(lost),
        Err(LoadError::BackgroundWorkFailed { .. })
    ));
    assert_eq!(desk.counters.failed, 1);
    assert_eq!(desk.counters.rehearsed, 0, "and nothing did the job in its place");
    // The next fight's job is done by a worker started in its place.
    let tag = desk.ask_for_catalog(input(640));
    frames_until(&mut workers, &mut courier, &mut desk, |desk| {
        desk.take_catalog(tag).unwrap().is_some()
    });
    assert_eq!(desk.counters.catalogs, 1);
}
