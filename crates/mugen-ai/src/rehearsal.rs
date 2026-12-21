//! [`Rehearsal`]: a character tries its moves once, before a fight, where nobody watches.
//!
//! What a character's files say of its moves is often little, and sometimes wrong. So before a
//! fight the engine measures the character itself: in a fight of its own, never the one that
//! is about to be played, the character stands against a copy of itself under rules where
//! nobody is knocked out, the timer never runs out and power starts full. It walks, crouches and
//! jumps, then enters each move of its catalog with a person's buttons and writes down what
//! happened ([`MoveMeasurements`]). Before each thing it tries, its fight is put back as it
//! was when both stood ready. Nothing of it is shown or heard.
//!
//! It is bounded, and comes out the same on every host: it has an allowance of ticks, each
//! counted once for every player and helper its fight holds, so that a character that keeps
//! many helpers measures fewer moves, the same ones everywhere. It runs a number of those at a
//! time, so that the background worker that does it can let go of it, or stop, between two
//! runs, and how it is cut into runs changes nothing in what it measures. Its fight draws from
//! a generator of its own, started from the catalog's digest.
//!
//! What it doesn't reach, or what doesn't come out, keeps what the files said.
//!
//! A character that keeps the steps of its motions in explods, which no buttons can be read
//! for, first presses a short list of buttons as a person would, with an allowance of its own
//! ([`motion_probe`]): what makes a move its files don't say the buttons of becomes a move
//! of a copy of its catalog, rehearsed with the others, each by itself.
//!
//! Last come the moves that hit nothing, with an allowance of their own, so that neither they
//! nor the attacks go without. After each, the character is watched with nothing held: one
//! that isn't as it was before may be in a mode ([`MoveMode`](mugen_characters::MoveMode)),
//! flying, transformed or in a stance, and that is looked into there and then
//! ([`mode_survey`]): what holding each direction does, which moves come out, what a hit
//! takes, and how long it lasts.
//!
//! After everything else, on the catalog as it will be, the states its commands ask the opponent
//! to be in are measured as finishing windows ([`WindowMeasurement`]), in fights of their own.

mod hostile_boxes;
mod jump_in_probe;
mod landing_probe;
mod mobility_probe;
mod mode_survey;
mod mode_watch;
mod motion_probe;
mod move_probe;
mod path_follower;
mod rehearsal_room;
mod steer_probe;
mod window_measurement;
#[cfg(test)]
mod window_measurement_tests;

use motion_probe::MotionProbe;
use mugen_characters::{
    AttackKind, AttackMeasurement, CharacterData, DistanceSpan, HostileSpan, MoveCatalog, MoveMeasurements,
    MoveMovement, MoveProfile, MoveRole, PressOutcome, PressedFrom, RehearsedMove, Stance,
};
use mugen_expressions::{cell, MoveType, StateType};
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;

use mugen_fight::{body_distance_x, FightData, FightRules, FightState, PERSON_COUNT};

use crate::computer_seat::body_size;
pub use jump_in_probe::JumpInRehearsal;
use mobility_probe::{MobilityEnd, MobilityKind, MobilityProbe};
use mode_survey::Survey;
use mode_watch::{ModeWatch, Restless};
use move_probe::{DummyHolds, MoveProbe, ProbeEnd, ProbeKind, DUMMY, SUBJECT};
use rehearsal_room::RehearsalRoom;
use steer_probe::{LastingProbe, SteerProbe};
pub use window_measurement::{
    changes_the_course, placements_for, put_in_own_state, FinisherKind, FinisherRun, HeldRun, PlacedRun, Placement,
    SeenAt, WindowMeasurement, WindowReport, FOLLOW_TICKS, MOST_FINISHER_TRIALS, MOST_PRESS_TICKS, MOST_STATES_KEPT,
    MOST_WINDOW_PLAYER_TICKS, MOST_WINDOW_TICKS, PRESS_AFTER_TICKS,
};

/// The allowance of a rehearsal: ticks of its fight, each counted once for every player and
/// helper in it. It is the same on every host, so that every host measures the same moves.
///
/// It is sized so that every character it was measured on gets through everything: the most
/// any of the thirteen took to try each attack, land it and have it guarded, 62,501
/// player-ticks (251 ms on a desktop for that one, all of the rehearsal), with a quarter more
/// for characters a little larger, rounded up to the thousand. A character larger than that
/// is cut short, its plain normals first in what it gets through, and what it didn't reach
/// says so.
pub const REHEARSAL_PLAYER_TICKS: u32 = 79_000;
/// The allowance of what comes after the attacks, counted the same way: the moves that hit
/// nothing, and the modes they lead to. It is apart from the first, so that a character with
/// many attacks still has its modes looked for, and one with many moves that hit nothing
/// still has its attacks measured. Sized as the first: the most any of the thirteen took,
/// 15,693 player-ticks, with a quarter more, rounded up to the thousand.
pub const MODE_PLAYER_TICKS: u32 = 20_000;
/// The allowance of the buttons pressed, before anything else, for the moves of a character
/// that keeps the steps of its motions in explods, counted the same way and apart from the
/// other two: what a person's list of presses, the presses that leave something out of them,
/// the other side and the checks after a walk and a crouch. Sized as the others: the most any
/// of the three measured characters that need it took to get through the whole list with its
/// checks, 11,304 player-ticks (105 ms on a desktop for that one, with the fight's opening),
/// with a quarter more, rounded up to the thousand.
pub const PROBE_PLAYER_TICKS: u32 = 15_000;

/// How long the two are waited on to stand ready, intro and all, before nothing is rehearsed.
const MOST_OPENING_TICKS: u32 = 600;
/// A button goes down once in this many ticks until the round is fought, as a person skips an
/// intro.
const SKIP_PRESS_EVERY: u32 = 8;
/// How long both have to have stood idle before anything is tried.
const SETTLED_TICKS: u32 = 20;
/// How long one try of an attack is given, and of a move that only moves.
const MOST_ATTACK_TICKS: i32 = 300;
const MOST_MOVEMENT_TICKS: i32 = 150;
/// The counts of a round's timer, which no try runs long enough to end.
const ROUND_TIME: i32 = 99;
/// What the plain ways of getting about are tried at: half a screen from the other player, with
/// room to go back and to jump forward.
const MOBILITY_DISTANCE_DIVISOR: f64 = 2.0;
/// A seed is a positive number that fits 31 bits.
const SEED_BITS: u64 = 0x7fff_ffff;
const DIGEST_HALF_BITS: u32 = 32;

/// How long the character is watched doing nothing, to find which of its variables change by
/// themselves and so tell no mode.
const IDLE_TICKS: i32 = 60;

/// Something to measure.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Task {
    Mobility(MobilityKind),
    /// Standing with nothing held: which variables change by themselves.
    Idle,
    /// The move at this place of the catalog, which only moves.
    Movement(u16),
    /// The move at this place of the catalog, which attacks: when and where it reaches, and
    /// when its player is free again.
    Attack(u16),
    /// What the attack at this place of the catalog takes from someone standing where it
    /// reaches.
    Damage(u16),
    /// Whether a guard stops the attack at this place of the catalog, when its files don't say.
    Guard(u16),
}

/// Which try of an attack this is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pass {
    /// With the other player where it started: when and where the attack reaches, and when its
    /// player is free again.
    Timeline,
    /// With the other player standing idle where the attack was first seen to reach: what a
    /// hit takes.
    Hit,
    /// The same, with the two as near as they stand, when that reached nobody.
    HitClose,
    /// With the other player holding back where the attack hit, standing and crouching.
    GuardStanding,
    GuardCrouching,
}

/// What trying to hit someone with a move has come to so far.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum HitTry {
    #[default]
    NotTried,
    /// It was tried, and touched nobody.
    Missed,
    /// It took something, with the other player this far away. `None` for where it started.
    Landed { distance: Option<f64> },
}

/// An attack being tried, over its passes.
#[derive(Clone, Copy, PartialEq, Debug)]
struct AttackRun {
    probe: MoveProbe,
    pass: Pass,
    /// What the passes before this one found.
    found: Option<AttackMeasurement>,
    /// How far the other player was put for this pass. `None` for where it started.
    distance: Option<f64>,
}

/// What is being tried right now.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Running {
    Mobility(MobilityProbe),
    Movement(MoveProbe),
    Attack(AttackRun),
    /// Nothing held, for this many ticks so far.
    Idle {
        ticks: i32,
    },
    /// Nothing held after a move that hits nothing: what it left its player in.
    Watch(ModeWatch),
    /// The parts of looking into a mode: a direction held, walking forward, a move tried, a
    /// hit compared, and nothing held for as long as the mode is watched to last.
    Steer(SteerProbe),
    ModeWalk(MobilityProbe),
    ModeTry(MoveProbe),
    ModeHit(MoveProbe),
    Lasting(LastingProbe),
}

/// What the press of a move tried was read to come out as, where it was tried from, and what
/// did: one witness of the reading of a command file's entries. Only a reading that says
/// for sure is witnessed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Witness {
    pub move_index: u16,
    /// The state the move's buttons lead to.
    pub state: i32,
    pub predicted: PressOutcome,
    /// What the press was read from.
    pub between_bodies: Option<DistanceSpan>,
    pub between_axes: Option<DistanceSpan>,
    pub came_out: bool,
    /// The state its player was in when the try ended: what came out instead, when the move
    /// didn't.
    pub state_at_the_end: i32,
}

impl Witness {
    /// Whether what came out contradicts what was read: a press read to make its move that
    /// didn't, or one read never to make it that did.
    pub fn contradicts(&self) -> bool {
        match self.predicted {
            PressOutcome::ThisMove => !self.came_out,
            PressOutcome::AnotherMove { .. } => self.came_out,
            PressOutcome::CantTell => false,
        }
    }
}

/// A move found by pressing buttons that came out in a state another move was measured in
/// first: that measurement is the one kept for the state.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ProbedVariant {
    pub move_index: u16,
    /// What it measured is what was kept.
    pub measured_the_same: bool,
}

/// A reading waiting for the try that witnesses it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Awaiting {
    move_index: u16,
    predicted: PressOutcome,
    from: PressedFrom,
}

/// Which fight a try starts from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum From {
    /// As it was when both stood ready.
    Ready,
    /// As it was when the mode being looked into was found.
    Mode,
}

/// How far a rehearsal has got.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    /// The round's start: the two aren't standing ready yet.
    Opening {
        ticks: u32,
        settled_ticks: u32,
    },
    /// Buttons pressed for the moves no buttons could be read for.
    Probing,
    Measuring,
    Over,
}

/// A character trying its moves in a fight of its own. See the module's notes.
pub struct Rehearsal {
    room: RehearsalRoom,
    /// The buttons being pressed for the moves no buttons could be read for, while they are,
    /// and the catalog with the moves they found, once there are any: what is rehearsed then.
    probe: Option<MotionProbe>,
    catalog: Option<MoveCatalog>,
    /// Each found move that came out where its state had already been measured by another,
    /// and whether it measured the same.
    variants: Vec<ProbedVariant>,
    /// The fight things are tried in, and the same fight as it was when both stood ready, which
    /// it is put back to before each try.
    sandbox: FightState,
    start: FightState,
    /// The same fight as it was when the mode being looked into was found. None is kept
    /// until a mode is.
    mode_start: Option<FightState>,
    stage: Stage,
    tasks: Vec<Task>,
    /// The place of the first task that counts against the second allowance.
    first_mode_task: usize,
    next_task: usize,
    /// The variables that change by themselves, and the mode being looked into.
    restless: Restless,
    survey: Option<Survey>,
    /// The states a move left the character in that turned out to be no mode: poses.
    dismissed_states: Vec<i32>,
    /// Whether the first allowance ran out before everything it is for was got to.
    cut_short: bool,
    running: Option<Running>,
    /// What came of trying to hit with each move, by their places in the catalog.
    hit_tries: Vec<HitTry>,
    /// The reading of the try under way, and every one witnessed so far.
    awaiting: Option<Awaiting>,
    witnesses: Vec<Witness>,
    measurements: MoveMeasurements,
}

impl Rehearsal {
    /// A rehearsal of `character`, whose catalog is the one made from its files, for a game
    /// `game_width` wide. Nothing has run yet.
    pub fn new(character: &CharacterData, game_width: u32) -> Self {
        let room = RehearsalRoom::new(game_width);
        let data = room.data(character);
        let rules = FightRules {
            demo: true,
            ..FightRules::default()
        };
        let seed = seed_from(character.moves.digest());
        let sandbox = FightState::new(data, Random::new(seed), ROUND_TIME).with_rules(data, rules);
        let start = sandbox.clone();
        let move_count = character.moves.moves().len();
        let (tasks, first_mode_task) = tasks_for(character, &character.moves);
        Self {
            room,
            probe: None,
            catalog: None,
            variants: Vec::new(),
            sandbox,
            start,
            mode_start: None,
            stage: Stage::Opening {
                ticks: 0,
                settled_ticks: 0,
            },
            tasks,
            first_mode_task,
            next_task: 0,
            restless: Restless::default(),
            survey: None,
            dismissed_states: Vec::new(),
            cut_short: false,
            running: None,
            hit_tries: vec![HitTry::NotTried; move_count],
            awaiting: None,
            witnesses: Vec::new(),
            measurements: MoveMeasurements {
                moves: vec![RehearsedMove::NotReached; move_count],
                ..MoveMeasurements::default()
            },
        }
    }

    /// Runs it on, with the same `character` each time, for about `player_ticks` of its
    /// allowance: ticks of its fight, each counted once for every player and helper in it,
    /// which is what a tick costs. True once it is over. How much each call runs changes
    /// nothing in what is measured.
    pub fn advance(&mut self, character: &CharacterData, player_ticks: u32) -> bool {
        let spent_before = self.spent();
        loop {
            let mut found: Option<MoveCatalog> = None;
            let Self {
                room,
                probe,
                catalog,
                variants,
                sandbox,
                start,
                mode_start,
                stage,
                tasks,
                first_mode_task,
                next_task,
                restless,
                survey,
                dismissed_states,
                cut_short,
                running,
                hit_tries,
                awaiting,
                witnesses,
                measurements,
            } = self;
            let mut run = Run {
                data: room.data(character),
                character,
                catalog: catalog.as_ref().unwrap_or(&character.moves),
                probe,
                found: &mut found,
                variants,
                sandbox,
                start,
                mode_start,
                stage,
                tasks,
                first_mode_task: *first_mode_task,
                next_task,
                restless,
                survey,
                dismissed_states,
                cut_short,
                running,
                hit_tries,
                awaiting,
                witnesses,
                measurements,
            };
            while run.spent() - spent_before < player_ticks {
                if !run.tick() || run.found.is_some() {
                    break;
                }
            }
            let Some(found) = found else {
                break;
            };
            // What is rehearsed from now on is the catalog with the moves found, after the
            // files' own, each by itself.
            let (tasks, first_mode_task) = tasks_for(character, &found);
            self.tasks = tasks;
            self.first_mode_task = first_mode_task;
            let move_count = found.moves().len();
            self.hit_tries.resize(move_count, HitTry::NotTried);
            self.measurements.moves.resize(move_count, RehearsedMove::NotReached);
            self.catalog = Some(found);
        }
        self.is_over()
    }

    /// What it has spent of its allowances so far, in player-ticks.
    fn spent(&self) -> u32 {
        let probed = self.measurements.probe.as_ref().map_or(0, |report| report.player_ticks);
        self.measurements.counters.player_ticks + probed + self.probe.as_ref().map_or(0, MotionProbe::player_ticks)
    }

    /// The moves found by pressing buttons that came out in a state another move was
    /// measured in first, and whether each measured the same: for whoever checks the
    /// rehearsal.
    pub fn variants(&self) -> &[ProbedVariant] {
        &self.variants
    }

    pub fn is_over(&self) -> bool {
        self.stage == Stage::Over
    }

    /// Every reading of a press that said for sure what it comes out as, with what came out
    /// where it was tried: for whoever checks the reading. Those that contradict it are kept
    /// in the measurements too, as a bit each.
    pub fn witnesses(&self) -> &[Witness] {
        &self.witnesses
    }

    /// What was measured so far: all of it, once the rehearsal is over.
    pub fn measurements(&self) -> &MoveMeasurements {
        &self.measurements
    }

    /// What was measured. Of a rehearsal that isn't over, less than it would have: a host that
    /// can't let it finish goes without, so that every host plays by the same numbers.
    pub fn into_measurements(self) -> MoveMeasurements {
        self.measurements
    }
}

/// Rehearses `character` from start to end, here and now, and puts what was measured into its
/// catalog, which is the one made from its files. A game never does: it hands the same work to
/// a background worker. This is for tests and tools.
pub fn rehearse_moves(character: &mut CharacterData, game_width: u32) {
    let mut rehearsal = Rehearsal::new(character, game_width);
    while !rehearsal.advance(character, u32::MAX) {}
    // The jump-ins, rehearsed after the rest on the catalog as it will be: by the steps a game's
    // worker takes, here all in one.
    let measured = rehearsal.catalog_as_it_will_be(character);
    let jump_ins = match rehearsal.start_jump_ins(character, &measured) {
        Some(mut jump_ins) => {
            while !rehearsal.advance_jump_ins(character, &measured, &mut jump_ins, u32::MAX) {}
            jump_ins.into_facts()
        }
        None => Default::default(),
    };
    // The landings, rehearsed on the same catalog.
    let landing = rehearsal.rehearse_landings(character, &measured);
    // And its finishing windows, by the same steps too.
    let mut windows = WindowMeasurement::new(character, &measured, game_width);
    windows.run_to_the_end(character, &measured);
    let mut measurements = rehearsal.into_measurements();
    measurements.finishing_windows = windows.into_facts();
    character.moves.take_measurements(measurements);
    character.moves.set_jump_ins(jump_ins);
    character.moves.set_landing(landing);
}

impl Rehearsal {
    /// `character`'s catalog as it will be once what this rehearsal measured is
    /// put into it: the one its files give, with the measurements taken. What the jump-ins are
    /// rehearsed on, by [`rehearse_moves`] and by a game's worker alike.
    pub fn catalog_as_it_will_be(&self, character: &CharacterData) -> MoveCatalog {
        let mut measured = character.moves.clone();
        measured.take_measurements(self.measurements().clone());
        measured
    }

    /// The jump-in rehearsal ([`jump_in_probe`]) to run once this rehearsal is over, on the
    /// catalog as it will be ([`Self::catalog_as_it_will_be`]), a step at a time
    /// ([`Self::advance_jump_ins`]): by a game's worker and by [`rehearse_moves`] alike. `None`
    /// when the two never stood ready (no jump-in facts, then).
    pub fn start_jump_ins(&self, character: &CharacterData, catalog: &MoveCatalog) -> Option<JumpInRehearsal> {
        if self.measurements.life_maximum == 0 {
            return None;
        }
        let data = self.room.data(character);
        Some(JumpInRehearsal::new(catalog, data.game_width as f64))
    }

    /// Goes on with `jump_ins` for about `player_ticks`; whether it is over.
    pub fn advance_jump_ins(
        &self,
        character: &CharacterData,
        catalog: &MoveCatalog,
        jump_ins: &mut JumpInRehearsal,
        player_ticks: u32,
    ) -> bool {
        let data = self.room.data(character);
        jump_ins.advance(&self.start, &data, catalog, player_ticks)
    }

    /// The landing rehearsal ([`landing_probe`]), once this rehearsal is over, on the catalog as
    /// it will be, all at once: by a game's worker and by [`rehearse_moves`] alike. Nothing when
    /// the two never stood ready.
    pub fn rehearse_landings(
        &self,
        character: &CharacterData,
        catalog: &MoveCatalog,
    ) -> mugen_characters::landing_facts::LandingFacts {
        if self.measurements.life_maximum == 0 {
            return Default::default();
        }
        let data = self.room.data(character);
        let mobility = catalog.mobility();
        let arc = |arc: Option<mugen_characters::JumpArc>| arc.map(|arc| (arc.take_off_ticks, arc.air_ticks));
        let arcs = [
            arc(mobility.jump_up),
            arc(mobility.jump_forward),
            arc(mobility.jump_back),
        ];
        let distance = data.game_width as f64 / MOBILITY_DISTANCE_DIVISOR;
        landing_probe::rehearse_landings(&self.start, &data, catalog, distance, arcs)
    }
}

/// What a rehearsal's fight draws its random numbers from: the catalog's digest, folded to a
/// seed.
fn seed_from(digest: u64) -> i32 {
    let folded = (digest ^ (digest >> DIGEST_HALF_BITS)) & SEED_BITS;
    (folded as i32).max(1)
}

/// Everything to measure of `character`, in order: how it gets about and its dashes; when and
/// where each attack reaches, its plain normals first (see [`FirstTry`]) and, among the rest,
/// those least is known of first; what each takes, those whose files don't say first; whether
/// a guard stops those whose files don't say. When the allowance runs short, what comes first
/// is what is had.
///
/// Then, from the place said and against the second allowance: which variables change by
/// themselves, and the other moves that hit nothing, those whose files hint at a condition
/// that outlasts them first. Each is followed by a look at what it left its player in.
fn tasks_for(character: &CharacterData, catalog: &MoveCatalog) -> (Vec<Task>, usize) {
    let mut tasks: Vec<Task> = [
        MobilityKind::WalkForward,
        MobilityKind::WalkBack,
        MobilityKind::Crouch,
        MobilityKind::JumpUp,
        MobilityKind::JumpForward,
        MobilityKind::JumpBack,
    ]
    .into_iter()
    .map(Task::Mobility)
    .collect();
    if character.constants.air_jump_count > 0 {
        tasks.push(Task::Mobility(MobilityKind::AirJump));
    }
    let moves = || catalog.moves().iter().enumerate();
    let with_role = |wanted: fn(MoveRole) -> bool| {
        moves()
            .filter(move |(_, profile)| wanted(profile.role))
            .map(|(index, _)| index as u16)
    };
    tasks.extend(with_role(|role| matches!(role, MoveRole::Dash | MoveRole::BackDash)).map(Task::Movement));
    let mut attacks: Vec<(u32, u16)> = moves()
        .filter(|(_, profile)| profile.role.attacks())
        .filter_map(|(index, profile)| Some((catalog.attack_of(profile)?.known.count(), index as u16)))
        .collect();
    attacks.sort_unstable();
    let attack_at = |index: u16| catalog.attack_of(&catalog.moves()[index as usize]);
    // Nothing to go by of what it takes: nothing at all, or more than a whole life bar.
    let damage_is_told = |index: &u16| {
        attack_at(*index).is_some_and(|attack| attack.known.damage && attack.damage <= character.constants.life)
    };
    let guard_is_told = |index: &u16| attack_at(*index).is_some_and(|attack| attack.known.guard);
    let indexes = || attacks.iter().map(|(_, index)| *index);
    let mut first_tries: Vec<u16> = indexes().collect();
    // A stable sort: each group keeps the order of those least is known of first.
    first_tries.sort_by_key(|index| FirstTry::of(&catalog.moves()[*index as usize]));
    tasks.extend(first_tries.into_iter().map(Task::Attack));
    tasks.extend(indexes().filter(|index| !damage_is_told(index)).map(Task::Damage));
    tasks.extend(indexes().filter(damage_is_told).map(Task::Damage));
    tasks.extend(indexes().filter(|index| !guard_is_told(index)).map(Task::Guard));
    let first_mode_task = tasks.len();
    let hints = catalog.lasting_hints();
    let hinted = |index: &u16| hints.binary_search(index).is_ok();
    let utilities = || with_role(|role| role == MoveRole::Utility);
    if utilities().next().is_some() {
        tasks.push(Task::Idle);
    }
    tasks.extend(utilities().filter(hinted).map(Task::Movement));
    tasks.extend(utilities().filter(|index| !hinted(index)).map(Task::Movement));
    (tasks, first_mode_task)
}

/// Where an attack comes among the first tries of a character's attacks. A plain normal is an
/// attack the catalog gives the role of a quick or slower attack on the ground, or of one that
/// has to be guarded crouching or standing ([`MoveRole::Poke`], [`MoveRole::Heavy`],
/// [`MoveRole::Low`], [`MoveRole::Overhead`]), and a strike made in the air that isn't a hyper
/// attack ([`MoveRole::AirAttack`]: the role doesn't tell a special made in the air from a plain
/// one).
/// They are the moves a person reaches for most, and a character with many moves would
/// otherwise have them tried last, as its files often say the most of them.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum FirstTry {
    StandingNormal,
    CrouchingNormal,
    AirNormal,
    /// Throws, what fires something, specials and hyper attacks.
    Other,
}

impl FirstTry {
    fn of(profile: &MoveProfile) -> Self {
        match (profile.role, profile.stance) {
            (MoveRole::AirAttack, _) => Self::AirNormal,
            (MoveRole::Poke | MoveRole::Heavy | MoveRole::Low | MoveRole::Overhead, Stance::Crouching) => {
                Self::CrouchingNormal
            }
            (MoveRole::Poke | MoveRole::Heavy | MoveRole::Low | MoveRole::Overhead, _) => Self::StandingNormal,
            _ => Self::Other,
        }
    }
}

/// A rehearsal while it runs: its parts, and what its fight reads.
struct Run<'a> {
    data: FightData<'a>,
    character: &'a CharacterData,
    catalog: &'a MoveCatalog,
    probe: &'a mut Option<MotionProbe>,
    /// The catalog with the moves the probe found, once it has: what is rehearsed next.
    found: &'a mut Option<MoveCatalog>,
    variants: &'a mut Vec<ProbedVariant>,
    sandbox: &'a mut FightState,
    start: &'a mut FightState,
    mode_start: &'a mut Option<FightState>,
    stage: &'a mut Stage,
    tasks: &'a [Task],
    first_mode_task: usize,
    next_task: &'a mut usize,
    restless: &'a mut Restless,
    survey: &'a mut Option<Survey>,
    dismissed_states: &'a mut Vec<i32>,
    cut_short: &'a mut bool,
    running: &'a mut Option<Running>,
    hit_tries: &'a mut [HitTry],
    awaiting: &'a mut Option<Awaiting>,
    witnesses: &'a mut Vec<Witness>,
    measurements: &'a mut MoveMeasurements,
}

impl Run<'_> {
    /// Runs one tick of the rehearsal's fight. False when there is nothing left to run.
    fn tick(&mut self) -> bool {
        match *self.stage {
            Stage::Over => false,
            Stage::Opening { .. } => {
                self.open();
                true
            }
            Stage::Probing => {
                self.probe_on();
                true
            }
            Stage::Measuring => {
                if self.running.is_none() && !self.start_next() {
                    let got_to_the_end = *self.next_task >= self.tasks.len();
                    self.measurements.counters.finished = got_to_the_end && !*self.cut_short;
                    *self.stage = Stage::Over;
                    return false;
                }
                self.try_on();
                true
            }
        }
    }

    /// What has been spent of the allowances so far, in player-ticks.
    fn spent(&self) -> u32 {
        let probed = self.measurements.probe.as_ref().map_or(0, |report| report.player_ticks);
        self.measurements.counters.player_ticks + probed + self.probe.as_ref().map_or(0, MotionProbe::player_ticks)
    }

    /// A tick of the buttons pressed for the moves no buttons could be read for; once they
    /// are through, what they found is kept, and a copy of the catalog with those moves made.
    fn probe_on(&mut self) {
        let Some(probe) = self.probe.as_mut() else {
            *self.stage = Stage::Measuring;
            return;
        };
        if probe.tick(
            self.sandbox,
            self.start,
            &self.data,
            self.catalog,
            &self.character.commands,
        ) {
            return;
        }
        let Some(probe) = self.probe.take() else {
            return;
        };
        let (found, report) = probe.finish();
        if !found.is_empty() {
            let mut catalog = self.catalog.clone();
            catalog.add_probed(&found);
            *self.found = Some(catalog);
        }
        self.measurements.probed = found;
        self.measurements.probe = Some(report);
        *self.stage = Stage::Measuring;
    }

    /// Runs the sandbox for a tick with `held`, and counts it.
    fn run_tick(&mut self, held: [ButtonSet; PERSON_COUNT]) {
        self.sandbox.tick(&self.data, held);
        let players = self.sandbox.players.in_use().count() as u32;
        let after_the_attacks = self.is_after_the_attacks();
        let counters = &mut self.measurements.counters;
        counters.ticks += 1;
        counters.player_ticks += players;
        counters.mode_player_ticks += if after_the_attacks { players } else { 0 };
        counters.most_players = counters.most_players.max(players);
    }

    /// Whether what is being tried counts against the second allowance: the moves that hit
    /// nothing, and the modes.
    fn is_after_the_attacks(&self) -> bool {
        *self.next_task > self.first_mode_task
    }

    /// Whether there is allowance left for what is being tried.
    fn has_allowance(&self) -> bool {
        let counters = &self.measurements.counters;
        if self.is_after_the_attacks() {
            counters.mode_player_ticks < MODE_PLAYER_TICKS
        } else {
            counters.player_ticks - counters.mode_player_ticks < REHEARSAL_PLAYER_TICKS
        }
    }

    /// A tick of the round's start: a button now and then, as a person skips an intro, until
    /// both have stood idle and free for a while. That is how the fight is kept, to be put
    /// back to before each try.
    fn open(&mut self) {
        let Stage::Opening { ticks, settled_ticks } = *self.stage else {
            return;
        };
        let presses = !self.sandbox.is_fought() && ticks % SKIP_PRESS_EVERY == SKIP_PRESS_EVERY - 1;
        let held = if presses {
            ButtonSet::EMPTY.with(PlayerButton::A)
        } else {
            ButtonSet::EMPTY
        };
        self.run_tick([held, ButtonSet::EMPTY]);
        let ready = self.sandbox.is_fought()
            && self.sandbox.players.roots().iter().all(|player| {
                player.has_control()
                    && player.state_type() == StateType::Standing
                    && player.move_type() == MoveType::Idle
            });
        let settled_ticks = if ready { settled_ticks + 1 } else { 0 };
        *self.stage = if settled_ticks >= SETTLED_TICKS {
            // Power starts full here, whatever the fight's own rules start it at, so that a move
            // that takes power comes out of its buttons.
            for player in self.sandbox.players.roots_mut() {
                player.cells[cell::POWER] = player.power_maximum();
            }
            self.start.clone_from(self.sandbox);
            self.measurements.life_maximum = self.sandbox.players[DUMMY].life_maximum();
            self.measurements.rest_state = self.sandbox.players[SUBJECT].state_number();
            if self.catalog.unreached().is_empty() {
                Stage::Measuring
            } else {
                let scale = self.subject_scale();
                *self.probe = Some(MotionProbe::new(self.catalog, &self.character.commands, scale));
                Stage::Probing
            }
        } else if ticks + 1 >= MOST_OPENING_TICKS || !self.has_allowance() {
            Stage::Over
        } else {
            Stage::Opening {
                ticks: ticks + 1,
                settled_ticks,
            }
        };
    }

    /// Starts on the next thing to measure that needs the fight run. False when there is none
    /// left, or no allowance for it.
    fn start_next(&mut self) -> bool {
        // A mode being looked into comes before anything else.
        if self.survey.is_some() && self.survey_on() {
            return true;
        }
        loop {
            // The attacks' allowance being spent doesn't stop what has its own.
            if *self.next_task < self.first_mode_task && !self.has_allowance() {
                *self.next_task = self.first_mode_task;
                *self.cut_short = true;
            }
            let Some(task) = self.tasks.get(*self.next_task).copied() else {
                return false;
            };
            *self.next_task += 1;
            if !self.has_allowance() {
                *self.next_task -= 1;
                return false;
            }
            if self.start_on(task) {
                return true;
            }
        }
    }

    /// Puts the fight back as it was when both stood ready, with the other player `distance`
    /// in front of the one that rehearses when one is given.
    fn put_back(&mut self, distance: Option<f64>) {
        self.put_back_to(From::Ready, distance);
    }

    /// Puts the fight back as it was at `from`, with the other player `distance` in front of
    /// the one that rehearses when one is given.
    fn put_back_to(&mut self, from: From, distance: Option<f64>) {
        match (from, self.mode_start.as_ref()) {
            (From::Mode, Some(mode_start)) => self.sandbox.clone_from(mode_start),
            (From::Ready, _) | (From::Mode, None) => self.sandbox.clone_from(self.start),
        }
        if let Some(distance) = distance {
            let me = &self.sandbox.players[SUBJECT];
            let x = if me.facing.is_left() {
                me.position.x - distance
            } else {
                me.position.x + distance
            };
            self.sandbox.players[DUMMY].position.x = x;
        }
    }

    /// How far apart the two started.
    fn starting_distance(&self) -> f64 {
        (self.start.players[DUMMY].position.x - self.start.players[SUBJECT].position.x).abs()
    }

    /// How far apart the two are when they stand as near as bodies do, and a little.
    fn touching_distance(&self) -> f64 {
        let scale = self
            .data
            .characters
            .get(self.start.players[SUBJECT].character)
            .local_scale_in(self.data.game_width)
            .factor();
        let front = |slot: usize| body_size(&self.start.players[slot], scale).front as f64;
        front(SUBJECT) + front(DUMMY) + 1.0
    }

    /// Starts on `task`. False for one settled without running anything.
    fn start_on(&mut self, task: Task) -> bool {
        match task {
            Task::Mobility(kind) => {
                self.put_back(Some(self.data.game_width as f64 / MOBILITY_DISTANCE_DIVISOR));
                let probe = MobilityProbe::start(kind, &self.sandbox.players[SUBJECT]);
                *self.running = Some(Running::Mobility(probe));
                true
            }
            Task::Idle => {
                self.put_back(None);
                *self.running = Some(Running::Idle { ticks: 0 });
                true
            }
            Task::Movement(index) => {
                let profile = self.catalog.moves()[index as usize];
                if !self.catalog.can_be_rehearsed(&profile) {
                    self.measurements.moves[index as usize] = RehearsedMove::FollowsAnother;
                    return false;
                }
                self.put_back(Some(self.data.game_width as f64 / MOBILITY_DISTANCE_DIVISOR));
                self.read_the_press(index);
                let probe = MoveProbe::start(
                    self.sandbox,
                    self.catalog,
                    index,
                    ProbeKind::Movement,
                    DummyHolds::Nothing,
                    MOST_MOVEMENT_TICKS,
                );
                *self.running = Some(Running::Movement(probe));
                true
            }
            Task::Attack(index) => {
                let profile = self.catalog.moves()[index as usize];
                // A move found by pressing buttons is rehearsed by itself, whatever was measured
                // in its state.
                let found = self.catalog.is_found_by_pressing(index);
                let outcome = if !self.catalog.can_be_rehearsed(&profile) {
                    Some(RehearsedMove::FollowsAnother)
                } else if self.measurements.attack_in_state(profile.state).is_some() && !found {
                    Some(RehearsedMove::SharesAState)
                } else {
                    None
                };
                if let Some(outcome) = outcome {
                    self.measurements.moves[index as usize] = outcome;
                    return false;
                }
                let distance = self.placed_by_the_reading(index, &profile);
                self.start_pass(index, Pass::Timeline, None, distance);
                self.read_the_press(index);
                true
            }
            Task::Damage(index) => {
                let profile = &self.catalog.moves()[index as usize];
                let came_out = self.measurements.moves[index as usize] == RehearsedMove::CameOut;
                if !came_out || self.hit_tries[index as usize] != HitTry::NotTried {
                    return false;
                }
                let found = self.measurements.attack_in_state(profile.state).copied();
                let attack = self.catalog.attack_of(profile);
                let (Some(found), Some(attack)) = (found, attack) else {
                    return false;
                };
                // Where what it hits with was first seen to reach: the other player's middle
                // goes there, no nearer than bodies stand and no farther than it started.
                let Some(reach) = first_reach(attack.kind, &found) else {
                    return false;
                };
                let reach = reach.reach_at_first.front as f64;
                let distance = reach.max(self.touching_distance()).min(self.starting_distance());
                self.start_pass(index, Pass::Hit, Some(found), Some(distance));
                true
            }
            Task::Guard(index) => {
                let profile = &self.catalog.moves()[index as usize];
                let HitTry::Landed { distance } = self.hit_tries[index as usize] else {
                    return false;
                };
                let Some(found) = self.measurements.attack_in_state(profile.state).copied() else {
                    return false;
                };
                self.start_pass(index, Pass::GuardStanding, Some(found), distance);
                true
            }
        }
    }

    /// How near the other player has to be for `profile` to be made at all, when every way it
    /// is made by standing free asks for one to be near, as a throw's does.
    fn nearness_asked_by(&self, profile: &MoveProfile) -> Option<i32> {
        let mut ways = self.catalog.ways_made_standing_free(profile);
        let mut nearest: Option<i32> = None;
        ways.try_for_each(|way| {
            let within = way.body_within()?;
            nearest = Some(nearest.map_or(within, |nearest| nearest.min(within)));
            Some(())
        })?;
        nearest
    }

    /// Where the other player stands for the first try of the attack at `index`, whose
    /// profile is `profile`: the first of the middle of the distances its own ways ask, where
    /// every way it is made by standing free asks one, where the two started, and as near as
    /// bodies stand, at which its press isn't read to make another move. Where it is read
    /// to make another at all of them, as near as its ways ask, as before.
    fn placed_by_the_reading(&mut self, index: u16, profile: &MoveProfile) -> Option<f64> {
        let asked = self
            .nearness_asked_by(profile)
            .map(|within| self.touching_distance() + within as f64 / 2.0);
        let candidates = [asked.map(Some), Some(None), Some(Some(self.touching_distance()))];
        for distance in candidates.into_iter().flatten() {
            self.put_back(distance);
            let from = self.pressed_from_here(profile);
            if !matches!(self.press_reads(index, &from), PressOutcome::AnotherMove { .. }) {
                return distance;
            }
        }
        asked
    }

    /// What the subject's press of `profile`'s buttons meets where the fight stands now, by
    /// the engine's own measures.
    fn pressed_from_here(&self, profile: &MoveProfile) -> PressedFrom {
        let me = &self.sandbox.players[SUBJECT];
        let dummy = &self.sandbox.players[DUMMY];
        let scale = self.subject_scale();
        let bodies = body_distance_x(me, scale, dummy, scale);
        let axes = (dummy.position.x - me.position.x) * me.facing.sign() as f64;
        let span = |distance: f64| DistanceSpan {
            least: distance.floor() as i32,
            most: distance.ceil() as i32,
        };
        let crouches = profile.stance == Stance::Crouching;
        let holds_still = !crouches && !self.catalog.press_holds_a_direction(profile);
        PressedFrom {
            state_type: if crouches {
                StateType::Crouching
            } else {
                me.state_type()
            },
            power: me.power(),
            state: holds_still.then(|| me.state_number()),
            between_bodies: Some(span(bodies)),
            between_axes: Some(span(axes)),
        }
    }

    /// What the press of the move at `index` reads as from `from`: its player gets into the
    /// move's stance first, and is standing or crouching when its last buttons go in as what
    /// its recipe holds on the way leaves it.
    fn press_reads(&self, index: u16, from: &PressedFrom) -> PressOutcome {
        let profile = &self.catalog.moves()[index as usize];
        let crouched_before = profile.stance == Stance::Crouching;
        let crouch_ticks = self.measurements.mobility.crouch_ticks;
        let control = self.sandbox.players[SUBJECT].has_control();
        let stance = self
            .catalog
            .stance_at_the_button(profile, crouched_before, crouch_ticks, control);
        self.catalog.press_makes_from(index, from, stance)
    }

    /// Reads what the press of the move at `index` comes out as, from where the fight stands
    /// now, for the try about to start to witness, when the reading says for sure. A move
    /// made in the air isn't read.
    fn read_the_press(&mut self, index: u16) {
        let profile = self.catalog.moves()[index as usize];
        *self.awaiting = None;
        if profile.stance == Stance::Air {
            return;
        }
        let from = self.pressed_from_here(&profile);
        let predicted = self.press_reads(index, &from);
        if predicted != PressOutcome::CantTell {
            *self.awaiting = Some(Awaiting {
                move_index: index,
                predicted,
                from,
            });
        }
    }

    /// The try of the move at `index` ended, its move coming out or not: what was read of its
    /// press is witnessed. A contradiction is kept, as a bit for the move, and the reading is
    /// never trusted for that press again.
    fn witness(&mut self, index: u16, came_out: bool) {
        let Some(awaiting) = self.awaiting.take().filter(|awaiting| awaiting.move_index == index) else {
            return;
        };
        let witness = Witness {
            move_index: index,
            state: self.catalog.moves()[index as usize].state,
            predicted: awaiting.predicted,
            between_bodies: awaiting.from.between_bodies,
            between_axes: awaiting.from.between_axes,
            came_out,
            state_at_the_end: self.sandbox.players[SUBJECT].state_number(),
        };
        if witness.contradicts() {
            self.measurements.contradict_press(index);
        }
        self.witnesses.push(witness);
    }

    /// Game units per unit of the rehearsed character's coordinates.
    fn subject_scale(&self) -> f64 {
        self.data
            .characters
            .get(self.start.players[SUBJECT].character)
            .local_scale_in(self.data.game_width)
            .game_units_per_local()
    }

    /// Starts a pass of the attack at `index`, with the other player `distance` away.
    fn start_pass(&mut self, index: u16, pass: Pass, found: Option<AttackMeasurement>, distance: Option<f64>) {
        self.put_back(distance);
        let dummy_holds = match pass {
            Pass::Timeline | Pass::Hit | Pass::HitClose => DummyHolds::Nothing,
            Pass::GuardStanding => DummyHolds::GuardStanding,
            Pass::GuardCrouching => DummyHolds::GuardCrouching,
        };
        let probe = MoveProbe::start(
            self.sandbox,
            self.catalog,
            index,
            ProbeKind::Attack,
            dummy_holds,
            MOST_ATTACK_TICKS,
        );
        *self.running = Some(Running::Attack(AttackRun {
            probe,
            pass,
            found,
            distance,
        }));
    }

    /// A tick of what is being tried, and what to do once it has ended.
    fn try_on(&mut self) {
        let Some(mut running) = self.running.take() else {
            return;
        };
        let nothing = [ButtonSet::EMPTY; PERSON_COUNT];
        let held = match &mut running {
            Running::Mobility(probe) | Running::ModeWalk(probe) => {
                [probe.held(&self.sandbox.players[SUBJECT]), ButtonSet::EMPTY]
            }
            Running::Movement(probe) | Running::ModeTry(probe) | Running::ModeHit(probe) => {
                probe.held(self.sandbox, self.catalog)
            }
            Running::Attack(run) => run.probe.held(self.sandbox, self.catalog),
            Running::Steer(probe) => [probe.held(&self.sandbox.players[SUBJECT]), ButtonSet::EMPTY],
            Running::Idle { .. } | Running::Watch(_) | Running::Lasting(_) => nothing,
        };
        self.run_tick(held);
        let me = &self.sandbox.players[SUBJECT];
        match &mut running {
            Running::Mobility(probe) => match probe.observe(me) {
                Some(end) => self.keep_mobility(probe.kind(), end),
                None => *self.running = Some(running),
            },
            Running::Movement(probe) => match probe.observe(self.sandbox, &self.data) {
                Some(end) => self.keep_movement(probe.index(), end),
                None => *self.running = Some(running),
            },
            Running::Attack(run) => match run.probe.observe(self.sandbox, &self.data) {
                Some(end) => self.pass_ended(*run, end),
                None => *self.running = Some(running),
            },
            Running::Idle { ticks } => {
                *ticks += 1;
                self.restless.watch(me, &self.start.players[SUBJECT]);
                if *ticks < IDLE_TICKS {
                    *self.running = Some(running);
                }
            }
            Running::Watch(watch) => match watch.observe(me, &self.start.players[SUBJECT], &*self.restless) {
                Some(end) => self.watch_ended(*watch, end),
                None => *self.running = Some(running),
            },
            Running::Steer(probe) => match probe.observe(me) {
                Some(end) => self.steer_ended(end),
                None => *self.running = Some(running),
            },
            Running::ModeWalk(probe) => match probe.observe(me) {
                Some(end) => self.mode_walk_ended(end),
                None => *self.running = Some(running),
            },
            Running::ModeTry(probe) => match probe.observe(self.sandbox, &self.data) {
                Some(end) => self.mode_try_ended(probe.index(), end),
                None => *self.running = Some(running),
            },
            Running::ModeHit(probe) => match probe.observe(self.sandbox, &self.data) {
                Some(end) => self.mode_hit_ended(probe.index(), end),
                None => *self.running = Some(running),
            },
            Running::Lasting(probe) => match probe.observe(me) {
                Some(end) => self.lasting_ended(end),
                None => *self.running = Some(running),
            },
        }
    }

    fn keep_mobility(&mut self, kind: MobilityKind, end: MobilityEnd) {
        let mobility = &mut self.measurements.mobility;
        match (kind, end) {
            (MobilityKind::WalkForward, MobilityEnd::Walk(speed)) => mobility.walk_forward = Some(speed),
            (MobilityKind::WalkBack, MobilityEnd::Walk(speed)) => mobility.walk_back = Some(speed),
            (MobilityKind::Crouch, MobilityEnd::Crouch(ticks)) => mobility.crouch_ticks = ticks,
            (MobilityKind::JumpUp, MobilityEnd::Jump(arc)) => mobility.jump_up = arc,
            (MobilityKind::JumpForward, MobilityEnd::Jump(arc)) => mobility.jump_forward = arc,
            (MobilityKind::JumpBack, MobilityEnd::Jump(arc)) => mobility.jump_back = arc,
            (MobilityKind::AirJump, MobilityEnd::Jump(arc)) => mobility.air_jump = arc,
            // A probe ends with what its kind measures.
            _ => {}
        }
    }

    fn keep_movement(&mut self, index: u16, end: ProbeEnd) {
        self.witness(index, end.came_out);
        if !end.came_out {
            self.measurements.moves[index as usize] = RehearsedMove::DidNotComeOut;
            return;
        }
        self.measurements.moves[index as usize] = RehearsedMove::CameOut;
        let movement = MoveMovement {
            move_index: index,
            ticks: end.measurement.control_back,
            travel: end.forward,
            air_ticks: end.air_ticks,
            shows_attack: end.showed_attack,
            falls_through_the_floor: end.falls_through_the_floor,
        };
        let movements = &mut self.measurements.movements;
        let place = movements.partition_point(|kept| kept.move_index < index);
        movements.insert(place, movement);
        // What it left its player in is looked at next, in the same fight.
        if self.catalog.moves()[index as usize].role == MoveRole::Utility && self.has_allowance() {
            self.start_watch(index, end);
        }
    }

    /// Whether the move at `index` is one found by pressing buttons whose state was measured
    /// already, through another move.
    fn measured_by_another(&self, index: u16) -> bool {
        let state = self.catalog.moves()[index as usize].state;
        self.catalog.is_found_by_pressing(index) && self.measurements.attack_in_state(state).is_some()
    }

    /// Keeps what was measured of an attacking state, in the place of what was kept of it
    /// before.
    fn keep_attack(&mut self, found: AttackMeasurement) {
        let attacks = &mut self.measurements.attacks;
        let place = attacks.partition_point(|kept| kept.state < found.state);
        match attacks.get_mut(place) {
            Some(kept) if kept.state == found.state => *kept = found,
            _ => attacks.insert(place, found),
        }
    }

    /// Keeps where what the fired attack at `index` sent out went, as its first try followed
    /// it, in the place of what was kept for its state before.
    fn keep_path(&mut self, index: u16, end: &ProbeEnd) {
        let profile = &self.catalog.moves()[index as usize];
        let fires = self
            .catalog
            .attack_of(profile)
            .is_some_and(|attack| attack.kind == AttackKind::Projectile);
        let Some(path) = end.path.finish(self.catalog, profile.state).filter(|_| fires) else {
            return;
        };
        let paths = &mut self.measurements.paths;
        let place = paths.partition_point(|kept| kept.state < path.state);
        match paths.get_mut(place) {
            Some(kept) if kept.state == path.state => *kept = path,
            _ => paths.insert(place, path),
        }
    }

    /// A pass of an attack has ended: takes in what it found, and starts the next pass there is
    /// reason and allowance for, or keeps the attack's measurement.
    fn pass_ended(&mut self, run: AttackRun, end: ProbeEnd) {
        let index = run.probe.index();
        if run.pass == Pass::Timeline {
            self.witness(index, end.came_out);
        }
        let found = match (run.pass, run.found) {
            (Pass::Timeline, _) if !end.came_out => {
                self.measurements.moves[index as usize] = RehearsedMove::DidNotComeOut;
                return;
            }
            (Pass::Timeline, _) if self.measured_by_another(index) => {
                // What was measured of its state first is kept; whether this measured the
                // same is said. Nothing more is tried of it.
                self.measurements.moves[index as usize] = RehearsedMove::CameOut;
                let state = self.catalog.moves()[index as usize].state;
                let kept = self.measurements.attack_in_state(state).copied();
                self.variants.push(ProbedVariant {
                    move_index: index,
                    measured_the_same: kept == Some(end.measurement),
                });
                self.hit_tries[index as usize] = HitTry::Missed;
                return;
            }
            (Pass::Timeline, _) | (_, None) => {
                self.measurements.moves[index as usize] = RehearsedMove::CameOut;
                if run.pass == Pass::Timeline {
                    self.keep_path(index, &end);
                }
                // A variable an attack leaves changed is one of those attacks keep, and
                // tells no mode.
                self.restless
                    .watch(&self.sandbox.players[SUBJECT], &self.start.players[SUBJECT]);
                end.measurement
            }
            (Pass::Hit | Pass::HitClose, Some(found)) => AttackMeasurement {
                damage: end.measurement.damage,
                ..found
            },
            (Pass::GuardStanding, Some(found)) => AttackMeasurement {
                guarded_standing: end.guarded,
                ..found
            },
            (Pass::GuardCrouching, Some(found)) => AttackMeasurement {
                guarded_crouching: end.guarded,
                ..found
            },
        };
        // Whether this pass was one that tries to hit, and what came of it.
        let tried_to_hit = matches!(run.pass, Pass::Timeline | Pass::Hit | Pass::HitClose);
        if tried_to_hit && found.damage.is_some() {
            self.hit_tries[index as usize] = HitTry::Landed { distance: run.distance };
        } else if run.pass != Pass::Timeline && tried_to_hit {
            self.hit_tries[index as usize] = HitTry::Missed;
        }
        // The pass that follows at once, of the same thing tried another way.
        let touching = self.touching_distance();
        let next = match run.pass {
            Pass::Hit if found.damage.is_none() && run.distance.is_some_and(|distance| distance > touching) => {
                Some(Pass::HitClose)
            }
            Pass::GuardStanding => Some(Pass::GuardCrouching),
            Pass::Timeline | Pass::Hit | Pass::HitClose | Pass::GuardCrouching => None,
        };
        match next {
            Some(Pass::HitClose) if self.has_allowance() => {
                self.start_pass(index, Pass::HitClose, Some(found), Some(touching));
            }
            Some(pass) if self.has_allowance() => self.start_pass(index, pass, Some(found), run.distance),
            _ => self.keep_attack(found),
        }
    }
}

/// What an attack of `kind` hits with first, of what was `found`: a strike's own boxes, or what
/// something fired sent out, and the other when its own was never seen.
fn first_reach(kind: AttackKind, found: &AttackMeasurement) -> Option<HostileSpan> {
    match kind {
        AttackKind::Projectile => found.sent.or(found.body),
        AttackKind::Strike | AttackKind::Throw => found.body.or(found.sent),
    }
}
