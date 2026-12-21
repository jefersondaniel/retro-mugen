//! [`WindowMeasurement`]: whether the states a character's commands ask its opponent to be in
//! ([`MoveCatalog::window_candidates`]) are finishing windows, measured in the rehearsal room,
//! and what the ways naming them do there. It is the last part of a rehearsal, run by the same
//! steps on the same worker, and what it measured goes into the catalog's measurements as
//! [`FinishingWindows`].
//!
//! Each candidate is measured in a fight of its own, started from the two standing ready, under
//! a fight's ordinary rules: unlike a rehearsal's, somebody can be knocked out there and the
//! round can be decided.
//!
//! - **The window.** The opponent, a copy of the character, is put in the state as a hit's
//!   `p2stateno` puts it in a state of its own ([`put_in_own_state`]), the measuring fighter
//!   holds nothing, and the fight runs for at most [`MOST_WINDOW_TICKS`]. A measured window is
//!   one in which the opponent never has control and dies, the measuring fighter never leaving
//!   where it stood ([`HeldRun::is_a_window`]).
//! - **The finisher.** For each measured window and each move with a way naming it, the opponent
//!   is put in the state again with the measuring fighter where the way asks it to be, and the
//!   move's buttons go in as a person's ([`MoveEntry`]): whether its state is entered, and what
//!   follows for the opponent for [`FOLLOW_TICKS`], and at least as long as the window ran with
//!   nobody doing anything. A finisher is a way whose state was entered and that changed how
//!   the window ends ([`changes_the_course`]): a move that only plays while the window runs its
//!   course is none, though its state was entered and the opponent died after.
//! - **The control.** What a press is set beside is the window run with nobody doing anything
//!   from the very placement the press was tried from: the window's own run for where the two
//!   stood, and one more run for each other placement a way is tried from, once a window. A
//!   held state whose course hangs on how near the other stands ends the same for a press that
//!   does nothing and for its control.
//! - **The far edge.** A way that asks a distance is tried first from the middle of its band.
//!   One that kills there is tried once more from its band's far edge ([`far_edge_for`]), with a
//!   control of its own: what its command lets it be pressed from isn't what its strike reaches,
//!   and one that doesn't kill from the far edge is kept as falling short of its band.
//!
//! What a character's measurement may spend is bounded: at most [`MOST_FINISHER_TRIALS`] ways
//! are tried, those of moves that make an attack first, as what can end a fight, then the rest,
//! each in the catalog's order, and the far edges after them all, while there is room; and at
//! most [`MOST_WINDOW_PLAYER_TICKS`] are run in all, controls included. What that leaves out is
//! counted ([`WindowReport::left_out`], [`WindowReport::far_edges_left_out`]): a way whose far
//! edge isn't tried keeps its whole band.
//!
//! A character whose commands propose no candidate pays nothing: no fight is made for it.
//! It runs a number of player-ticks at a time, as a rehearsal does, and how it is cut changes
//! nothing in what it measures.

use mugen_characters::{
    CharacterData, FinishingWindows, MeasuredFinisher, MeasuredWindow, MoveCatalog, MoveWay, Stance,
};
use mugen_expressions::{cell, MoveType, StateType};
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;
use mugen_states::DistanceMeasure;

use mugen_fight::{body_distance_x, screen_limits, FightData, FightRules, FightState, Player, PERSON_COUNT};

use super::move_probe::{DUMMY, SUBJECT};
use super::rehearsal_room::RehearsalRoom;
use super::{seed_from, MOST_OPENING_TICKS, ROUND_TIME, SETTLED_TICKS, SKIP_PRESS_EVERY};
use crate::MoveEntry;

/// How long a candidate is watched with nobody doing anything. A finishing window holds its
/// fighter some seconds: the one documented holds it about 250 ticks and takes its life about 30
/// later. Fifteen seconds, at the 60 ticks a second a fight runs at, leaves room for slower
/// ones.
pub const MOST_WINDOW_TICKS: u32 = 900;
/// How long the opponent is seen in the window before the buttons start: the two seen ticks a
/// computer player waits for.
pub const PRESS_AFTER_TICKS: u32 = 2;
/// How long the buttons are given to bring the move's state out once they start, as a
/// rehearsal gives an attack: the same five seconds.
pub const MOST_PRESS_TICKS: u32 = 300;
/// How long what follows a finishing move is watched once it came out: what its own ending
/// plays, some seconds.
pub const FOLLOW_TICKS: u32 = 900;
/// The most states a run keeps of each fighter, in the order they were first seen.
pub const MOST_STATES_KEPT: usize = 32;
/// The most ways of a character's moves pressed in its windows, in all: those of the moves the
/// catalog has first, from every placement each is tried from. The most the games at hand try
/// for one character is 8.
pub const MOST_FINISHER_TRIALS: usize = 24;
/// The most player-ticks a character's window measurement runs, its opening and every run
/// included: a run going when they are spent is given up and counted. The most the games at
/// hand spend on one character is 18,276, so none of theirs is cut.
pub const MOST_WINDOW_PLAYER_TICKS: u32 = 24_576;
/// How far past the least distance a way asks the measuring fighter stands, in game units, when
/// the way asks no most: a step past it, as a person stands.
const PAST_THE_LEAST: f32 = 8.0;
/// How far inside its band's far edge a way is tried from there, in game units: a distance
/// rounded or drifted on the first tick still within the band, which ends short of its most.
const INSIDE_THE_FAR_EDGE: f32 = 2.0;

/// A tick of a run, and the state a fighter was in then.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SeenAt {
    /// Counted from 1, the first tick after the opponent was put in the state.
    pub tick: u32,
    pub state: i32,
}

/// What one run showed of the opponent, from when it was put in a state.
#[derive(Clone, PartialEq, Debug)]
pub struct HeldRun {
    /// The state it was put in.
    pub window: i32,
    pub ticks: u32,
    pub player_ticks: u32,
    /// The first tick it had control on, alive: it got away.
    pub control_back: Option<SeenAt>,
    /// The first tick it had no life, or was knocked out.
    pub death: Option<SeenAt>,
    /// The first tick it was seen in another state than the one it was put in, or in one not of
    /// its own.
    pub left: Option<SeenAt>,
    /// The states each was seen in, in the order first seen, at most [`MOST_STATES_KEPT`].
    pub opponent_states: Vec<i32>,
    pub subject_states: Vec<i32>,
}

impl HeldRun {
    fn new(window: i32) -> Self {
        Self {
            window,
            ticks: 0,
            player_ticks: 0,
            control_back: None,
            death: None,
            left: None,
            opponent_states: Vec::new(),
            subject_states: Vec::new(),
        }
    }

    /// Takes in the tick that has just run. True once the run is over: the opponent dead or
    /// free.
    fn observe(&mut self, sandbox: &FightState) -> bool {
        self.ticks += 1;
        self.player_ticks = self
            .player_ticks
            .saturating_add(sandbox.players.in_use().count() as u32);
        let opponent = &sandbox.players[DUMMY];
        let subject = &sandbox.players[SUBJECT];
        note(&mut self.opponent_states, opponent.state_number());
        note(&mut self.subject_states, subject.state_number());
        let seen = SeenAt {
            tick: self.ticks,
            state: opponent.state_number(),
        };
        let in_the_window = opponent.state_number() == self.window && opponent.state_owner == opponent.character;
        if !in_the_window && self.left.is_none() {
            self.left = Some(seen);
        }
        if opponent.life() <= 0 || opponent.cells[cell::ALIVE] == 0 {
            self.death = Some(seen);
            return true;
        }
        if opponent.has_control() {
            self.control_back = Some(seen);
            return true;
        }
        false
    }

    /// Whether it showed a finishing window: the opponent never had control and died, the
    /// measuring fighter never leaving `rest_state`, where it stood.
    pub fn is_a_window(&self, rest_state: i32) -> bool {
        let stood = self.subject_states.iter().all(|state| *state == rest_state);
        self.control_back.is_none() && self.death.is_some() && stood
    }

    /// How it ended, in a word.
    pub fn end_word(&self) -> &'static str {
        match (self.death, self.control_back) {
            (Some(_), _) => "died",
            (None, Some(_)) => "got control back",
            (None, None) => "still held when the run ended",
        }
    }
}

/// Whether `pressed`, a run with a move's buttons pressed, changed how the window ends next to
/// `unattended`, the run of the same window from the same placement with nobody doing anything:
/// the opponent left the
/// window on another tick or for another state, got control back, or died on another tick or
/// in another state. A move that brings about just what the window would have, on the very tick
/// it would have, changes nothing worth pressing for.
pub fn changes_the_course(unattended: &HeldRun, pressed: &HeldRun) -> bool {
    pressed.left != unattended.left
        || pressed.control_back != unattended.control_back
        || pressed.death != unattended.death
}

/// What a way's buttons pressed in a window came to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FinisherKind {
    /// Its state was never entered.
    NeverCameOut,
    /// Its state was entered and the window ran its course all the same.
    ChangesNothing,
    /// It changed how the window ends, and the opponent died: a finisher.
    Kills,
    /// It changed how the window ends, and the opponent didn't die while it was followed: it
    /// got away, or the round ended some other way. Kept, and never pressed for.
    EndsItOtherwise,
}

/// Adds `state` to `states` when it isn't there yet and there is room.
fn note(states: &mut Vec<i32>, state: i32) {
    if !states.contains(&state) && states.len() < MOST_STATES_KEPT {
        states.push(state);
    }
}

/// Where the measuring fighter is put for a way's buttons.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Placement {
    /// Where the two stood ready.
    WhereTheyStarted,
    /// With bodies touching.
    Touching,
    /// With this many game units between their bodies' fronts.
    BetweenBodies(f32),
    /// With this many between their axes.
    BetweenAxes(f32),
    /// With the opponent as far in front as the screen lets it stand, the measuring fighter
    /// where it stood.
    AtTheScreensEdge,
}

/// The placements a way is tried from: the middle of the band it asks when it asks one, else
/// the two a rehearsal tries an attack from.
pub fn placements_for(way: &MoveWay) -> Vec<Placement> {
    if way.opponent_beyond.is_none() && way.opponent_within.is_none() {
        return vec![Placement::WhereTheyStarted, Placement::Touching];
    }
    let least = way.opponent_beyond.unwrap_or(0).max(0) as f32;
    let distance = match way.opponent_within {
        Some(within) => (least + (within as f32).max(least)) / 2.0,
        None => least + PAST_THE_LEAST,
    };
    vec![match way.distance_measure {
        DistanceMeasure::BetweenBodies => Placement::BetweenBodies(distance),
        DistanceMeasure::BetweenAxes => Placement::BetweenAxes(distance),
    }]
}

/// Where a way that asks a distance is tried from once more, when it killed from the middle of
/// its band: just inside its band's far edge, or, for a band that has none, as far apart as the
/// screen lets the two stand. `None` for a way that asks no distance, and for a band too narrow
/// to have a far edge apart from its middle.
pub fn far_edge_for(way: &MoveWay) -> Option<Placement> {
    if way.opponent_beyond.is_none() && way.opponent_within.is_none() {
        return None;
    }
    let Some(within) = way.opponent_within else {
        return Some(Placement::AtTheScreensEdge);
    };
    let least = way.opponent_beyond.unwrap_or(0).max(0) as f32;
    let middle = (least + (within as f32).max(least)) / 2.0;
    let far = within as f32 - INSIDE_THE_FAR_EDGE;
    if far <= middle {
        return None;
    }
    Some(match way.distance_measure {
        DistanceMeasure::BetweenBodies => Placement::BetweenBodies(far),
        DistanceMeasure::BetweenAxes => Placement::BetweenAxes(far),
    })
}

/// A move's buttons pressed with the opponent in a window, and what came of it.
#[derive(Clone, PartialEq, Debug)]
pub struct FinisherRun {
    pub window: i32,
    pub move_index: u16,
    /// The way naming the window whose band it was tried from, by its place among the move's.
    pub way: u16,
    pub destination: i32,
    pub placement: Placement,
    /// It is the way's second trial, from its band's far edge ([`far_edge_for`]).
    pub at_the_far_edge: bool,
    /// Between the two bodies' fronts, and between their axes, when the buttons started, in
    /// game units.
    pub body_distance: f64,
    pub axes_distance: f64,
    /// The tick of the run its first button went in on, once it did.
    pub first_button: Option<u32>,
    /// The tick of the run its state was first seen on.
    pub came_out: Option<u32>,
    /// What its player was in on the tick before its state was entered.
    pub stance: Stance,
    pub run: HeldRun,
}

/// A window run with nobody doing anything from a placement other than where the two stood: a
/// press's control.
#[derive(Clone, PartialEq, Debug)]
pub struct PlacedRun {
    pub placement: Placement,
    pub run: HeldRun,
}

/// A way of a move, by the move's place in the catalog and the way's among the move's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct WayOf {
    move_index: u16,
    way: u16,
}

/// One thing measured.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Task {
    Window {
        candidate: usize,
    },
    /// A control; for the far edge of `far_edge_of` when it is one, run only when that way
    /// killed nearer and the placement has no control yet.
    Control {
        candidate: usize,
        placement: Placement,
        far_edge_of: Option<WayOf>,
    },
    Finisher {
        candidate: usize,
        move_index: u16,
        way: u16,
        placement: Placement,
        at_the_far_edge: bool,
    },
}

/// A move's buttons being pressed.
#[derive(Clone, PartialEq, Debug)]
struct Press {
    entry: MoveEntry,
    started: bool,
    pressing: bool,
    finisher: FinisherRun,
}

#[derive(Clone, PartialEq, Debug)]
enum Running {
    Window(Box<HeldRun>),
    Control(Box<PlacedRun>),
    Finisher(Box<Press>),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Opening { ticks: u32, settled_ticks: u32 },
    Measuring,
    Over,
}

/// What a measurement found and spent.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct WindowReport {
    /// The states measured, those the catalog proposes.
    pub candidates: Vec<i32>,
    /// Whether the two ever stood ready: nothing is measured otherwise.
    pub stood_ready: bool,
    /// The measuring fighter's state while it stood ready.
    pub rest_state: i32,
    pub windows: Vec<HeldRun>,
    /// The controls of the placements other than where the two stood.
    pub controls: Vec<PlacedRun>,
    pub finishers: Vec<FinisherRun>,
    /// Ways naming a window that weren't tried, for [`MOST_FINISHER_TRIALS`] or
    /// [`MOST_WINDOW_PLAYER_TICKS`]; and runs given up when the player-ticks were spent, of
    /// windows or ways.
    pub left_out: u32,
    pub given_up: u32,
    /// Far edges of ways that killed nearer that weren't tried, for the same budgets: those ways
    /// keep their whole band.
    pub far_edges_left_out: u32,
    /// Fights started: the first, and one put back for each run.
    pub fights_started: u32,
    pub opening_player_ticks: u32,
    pub player_ticks: u32,
}

impl WindowReport {
    /// The runs that showed a window.
    pub fn measured_windows(&self) -> impl Iterator<Item = &HeldRun> {
        self.windows.iter().filter(|run| run.is_a_window(self.rest_state))
    }

    /// All it spent, in player-ticks.
    pub fn spent(&self) -> u32 {
        self.opening_player_ticks.saturating_add(self.player_ticks)
    }

    /// The run of the window `state` with nobody doing anything from `placement`, when it was
    /// made.
    pub fn unattended(&self, state: i32, placement: Placement) -> Option<&HeldRun> {
        if placement == Placement::WhereTheyStarted {
            return self.windows.iter().find(|run| run.window == state);
        }
        let control =
            (self.controls.iter()).find(|control| control.run.window == state && control.placement == placement);
        control.map(|control| &control.run)
    }

    /// Whether `tried` changed how its window ends, next to its control. Not, without one.
    pub fn changed(&self, tried: &FinisherRun) -> bool {
        (self.unattended(tried.window, tried.placement)).is_some_and(|control| changes_the_course(control, &tried.run))
    }

    /// Whether the way `way` of the move at `move_index` was tried in the window `window` from
    /// the middle of its band, or where its kind of way is first tried, and killed there.
    fn killed_nearer(&self, window: i32, way: WayOf) -> bool {
        (self.finishers.iter()).any(|tried| {
            !tried.at_the_far_edge
                && tried.window == window
                && tried.move_index == way.move_index
                && tried.way == way.way
                && self.kind_of(tried) == FinisherKind::Kills
        })
    }

    /// The trial from its band's far edge of the way `kept` was tried by, when it was made.
    pub fn far_edge_of(&self, kept: &FinisherRun) -> Option<&FinisherRun> {
        (self.finishers.iter()).find(|tried| {
            tried.at_the_far_edge
                && tried.window == kept.window
                && tried.move_index == kept.move_index
                && tried.way == kept.way
        })
    }

    /// Whether `kept`, a way kept as a finisher, was found to fall short of its band: it came
    /// out from its band's far edge and didn't kill from there. A far edge it didn't come out
    /// from, or one not tried, says nothing of it.
    pub fn falls_short_of_its_band(&self, kept: &FinisherRun) -> bool {
        self.far_edge_of(kept)
            .is_some_and(|far| far.came_out.is_some() && self.kind_of(far) != FinisherKind::Kills)
    }

    /// What `tried` came to.
    pub fn kind_of(&self, tried: &FinisherRun) -> FinisherKind {
        let changed = self.changed(tried);
        let died = tried
            .came_out
            .is_some_and(|came_out| tried.run.death.is_some_and(|death| death.tick >= came_out));
        match (tried.came_out, changed, died) {
            (None, _, _) => FinisherKind::NeverCameOut,
            (Some(_), false, _) => FinisherKind::ChangesNothing,
            (Some(_), true, true) => FinisherKind::Kills,
            (Some(_), true, false) => FinisherKind::EndsItOtherwise,
        }
    }

    /// What the catalog keeps of it: each measured window, with the ways that came out in it and
    /// changed how it ends; those after which the opponent died are its finishers.
    pub fn facts(&self) -> FinishingWindows {
        let mut facts = FinishingWindows::default();
        for run in self.measured_windows() {
            let (Some(death), first_finisher) = (run.death, facts.finishers.len()) else {
                continue;
            };
            let held_in_it = run.left.map_or(death.tick, |left| left.tick.min(death.tick));
            let finishers = (self.finishers.iter()).filter(|tried| tried.window == run.window);
            for tried in finishers.filter(|tried| !tried.at_the_far_edge) {
                let (Some(came_out), Some(first_button)) = (tried.came_out, tried.first_button) else {
                    continue;
                };
                if !self.changed(tried) {
                    continue;
                }
                let died_after = tried.run.death.filter(|death| death.tick >= came_out);
                // As far apart as the way's own condition reads distance.
                let pressed_at = match tried.placement {
                    Placement::BetweenAxes(_) => tried.axes_distance,
                    _ => tried.body_distance,
                };
                facts.finishers.push(MeasuredFinisher {
                    move_index: tried.move_index,
                    way: tried.way,
                    stance: tried.stance,
                    pressed_at: pressed_at.round().clamp(i16::MIN as f64, i16::MAX as f64) as i16,
                    entered_after: ticks(came_out.saturating_sub(first_button)),
                    opponent_died_after: died_after.map(|death| ticks(death.tick - came_out)),
                    falls_short_of_its_band: self.falls_short_of_its_band(tried),
                });
            }
            facts.windows.push(MeasuredWindow {
                state: run.window,
                held_in_it: ticks(held_in_it),
                dies_after: ticks(death.tick),
                first_finisher: first_finisher as u16,
                finisher_count: (facts.finishers.len() - first_finisher) as u16,
            });
        }
        facts.windows.sort_by_key(|window| window.state);
        facts
    }
}

/// A count of ticks as the catalog keeps it.
fn ticks(count: u32) -> u16 {
    count.min(u16::MAX as u32) as u16
}

/// The candidates of a character measured in the rehearsal room. See the module's notes.
pub struct WindowMeasurement {
    room: RehearsalRoom,
    /// Nothing, for a character with no candidate: nothing is measured.
    progress: Option<Box<Progress>>,
    report: WindowReport,
}

/// A measurement's fights and what is left of it.
struct Progress {
    sandbox: FightState,
    start: FightState,
    stage: Stage,
    tasks: Vec<Task>,
    next_task: usize,
    running: Option<Running>,
}

impl WindowMeasurement {
    /// A measurement of the candidates of `character`'s `catalog`, the one it will fight with,
    /// for a game `game_width` wide. Nothing has run yet.
    pub fn new(character: &CharacterData, catalog: &MoveCatalog, game_width: u32) -> Self {
        let room = RehearsalRoom::new(game_width);
        let candidates = catalog.window_candidates().to_vec();
        let progress = (!candidates.is_empty()).then(|| {
            let data = room.data(character);
            let seed = seed_from(character.moves.digest());
            let sandbox = FightState::new(data, Random::new(seed), ROUND_TIME).with_rules(data, FightRules::default());
            let start = sandbox.clone();
            Box::new(Progress {
                sandbox,
                start,
                stage: Stage::Opening {
                    ticks: 0,
                    settled_ticks: 0,
                },
                tasks: (0..candidates.len())
                    .map(|candidate| Task::Window { candidate })
                    .collect(),
                next_task: 0,
                running: None,
            })
        });
        let report = WindowReport {
            candidates,
            fights_started: progress.is_some() as u32,
            ..WindowReport::default()
        };
        Self { room, progress, report }
    }

    pub fn report(&self) -> &WindowReport {
        &self.report
    }

    pub fn is_over(&self) -> bool {
        self.progress
            .as_ref()
            .is_none_or(|progress| progress.stage == Stage::Over)
    }

    /// The fight as it was when the two stood ready, once they have.
    #[cfg(test)]
    pub(super) fn ready_fight(&self) -> Option<&FightState> {
        let progress = self.progress.as_ref()?;
        self.report.stood_ready.then_some(&progress.start)
    }

    /// Runs it on, with the same `character` and `catalog` each time, for about `player_ticks`:
    /// ticks of its fights, each counted once for every player and helper in them. True once it
    /// is over.
    pub fn advance(&mut self, character: &CharacterData, catalog: &MoveCatalog, player_ticks: u32) -> bool {
        let Some(progress) = self.progress.as_mut() else {
            return true;
        };
        let data = self.room.data(character);
        let report = &mut self.report;
        let spent_before = progress.spent(report);
        while progress.spent(report).saturating_sub(spent_before) < player_ticks {
            if !progress.tick(&data, catalog, report) {
                break;
            }
        }
        self.is_over()
    }

    /// Measures it all, here and now.
    pub fn run_to_the_end(&mut self, character: &CharacterData, catalog: &MoveCatalog) {
        while !self.advance(character, catalog, u32::MAX) {}
    }

    /// What the catalog keeps of what was measured.
    pub fn into_facts(self) -> FinishingWindows {
        self.report.facts()
    }
}

impl Progress {
    fn spent(&self, report: &WindowReport) -> u32 {
        let running = match &self.running {
            Some(Running::Window(run)) => run.player_ticks,
            Some(Running::Control(control)) => control.run.player_ticks,
            Some(Running::Finisher(press)) => press.finisher.run.player_ticks,
            None => 0,
        };
        report.spent().saturating_add(running)
    }

    /// One tick. False when there is nothing left to run.
    fn tick(&mut self, data: &FightData, catalog: &MoveCatalog, report: &mut WindowReport) -> bool {
        match self.stage {
            Stage::Over => false,
            Stage::Opening { .. } => {
                self.open(data, report);
                true
            }
            Stage::Measuring => {
                if self.spent(report) >= MOST_WINDOW_PLAYER_TICKS {
                    self.give_up(report);
                    return false;
                }
                if self.running.is_none() && !self.start_next(data, catalog, report) {
                    self.stage = Stage::Over;
                    return false;
                }
                self.run_on(data, catalog, report);
                true
            }
        }
    }

    /// Ends it, its player-ticks spent: the run going is given up and what wasn't tried counted.
    fn give_up(&mut self, report: &mut WindowReport) {
        if let Some(running) = self.running.take() {
            report.given_up += 1;
            let spent = match running {
                Running::Window(run) => run.player_ticks,
                Running::Control(control) => control.run.player_ticks,
                Running::Finisher(press) => press.finisher.run.player_ticks,
            };
            report.player_ticks = report.player_ticks.saturating_add(spent);
        }
        for task in &self.tasks[self.next_task..] {
            match task {
                Task::Finisher {
                    at_the_far_edge: false, ..
                } => report.left_out += 1,
                Task::Finisher {
                    at_the_far_edge: true, ..
                } => report.far_edges_left_out += 1,
                _ => {}
            }
        }
        self.next_task = self.tasks.len();
        self.stage = Stage::Over;
    }

    /// A tick of the round's start, as a rehearsal's: a button now and then until the round is
    /// fought, then until both have stood idle and free for a while.
    fn open(&mut self, data: &FightData, report: &mut WindowReport) {
        let Stage::Opening { ticks, settled_ticks } = self.stage else {
            return;
        };
        let presses = !self.sandbox.is_fought() && ticks % SKIP_PRESS_EVERY == SKIP_PRESS_EVERY - 1;
        let held = if presses {
            ButtonSet::EMPTY.with(PlayerButton::A)
        } else {
            ButtonSet::EMPTY
        };
        self.sandbox.tick(data, [held, ButtonSet::EMPTY]);
        report.opening_player_ticks =
            (report.opening_player_ticks).saturating_add(self.sandbox.players.in_use().count() as u32);
        let ready = self.sandbox.is_fought() && self.sandbox.players.roots().iter().all(stands_free);
        let settled_ticks = if ready { settled_ticks + 1 } else { 0 };
        self.stage = if settled_ticks >= SETTLED_TICKS {
            self.start.clone_from(&self.sandbox);
            report.stood_ready = true;
            report.rest_state = self.sandbox.players[SUBJECT].state_number();
            Stage::Measuring
        } else if ticks + 1 >= MOST_OPENING_TICKS {
            Stage::Over
        } else {
            Stage::Opening {
                ticks: ticks + 1,
                settled_ticks,
            }
        };
    }

    /// Starts the next task. False when there is none left.
    fn start_next(&mut self, data: &FightData, catalog: &MoveCatalog, report: &WindowReport) -> bool {
        loop {
            let Some(task) = self.tasks.get(self.next_task).copied() else {
                return false;
            };
            self.next_task += 1;
            match task {
                Task::Window { candidate } => {
                    let state = report.candidates[candidate];
                    self.put_back(data, Placement::WhereTheyStarted);
                    put_in_own_state(&mut self.sandbox, data, DUMMY, state);
                    self.running = Some(Running::Window(Box::new(HeldRun::new(state))));
                    return true;
                }
                Task::Control {
                    candidate,
                    placement,
                    far_edge_of,
                } => {
                    let state = report.candidates[candidate];
                    if let Some(way) = far_edge_of {
                        if !report.killed_nearer(state, way) || report.unattended(state, placement).is_some() {
                            continue;
                        }
                    }
                    self.put_back(data, placement);
                    put_in_own_state(&mut self.sandbox, data, DUMMY, state);
                    self.running = Some(Running::Control(Box::new(PlacedRun {
                        placement,
                        run: HeldRun::new(state),
                    })));
                    return true;
                }
                Task::Finisher {
                    candidate,
                    move_index,
                    way,
                    placement,
                    at_the_far_edge,
                } => {
                    let window = report.candidates[candidate];
                    // A move tried from one placement that came out and changed how the window
                    // ends isn't tried from the next: one that changed nothing from there may
                    // from nearer. Its far edge is tried only once it killed nearer.
                    let came_out_already = (report.finishers.iter()).any(|tried| {
                        tried.window == window
                            && tried.move_index == move_index
                            && tried.came_out.is_some()
                            && report.changed(tried)
                    });
                    let wanted = if at_the_far_edge {
                        report.killed_nearer(window, WayOf { move_index, way })
                    } else {
                        !came_out_already
                    };
                    if !wanted {
                        continue;
                    }
                    self.put_back(data, placement);
                    put_in_own_state(&mut self.sandbox, data, DUMMY, window);
                    let body_distance = self.body_distance(data);
                    let axes_distance = self.axes_distance();
                    self.running = Some(Running::Finisher(Box::new(Press {
                        entry: MoveEntry::default(),
                        started: false,
                        pressing: true,
                        finisher: FinisherRun {
                            window,
                            move_index,
                            way,
                            destination: catalog.moves()[move_index as usize].state,
                            placement,
                            at_the_far_edge,
                            body_distance,
                            axes_distance,
                            first_button: None,
                            came_out: None,
                            stance: Stance::Standing,
                            run: HeldRun::new(window),
                        },
                    })));
                    return true;
                }
            }
        }
    }

    /// A tick of what runs, and what to do once it has ended.
    fn run_on(&mut self, data: &FightData, catalog: &MoveCatalog, report: &mut WindowReport) {
        let Some(running) = self.running.take() else {
            return;
        };
        match running {
            Running::Window(mut run) => {
                self.sandbox.tick(data, [ButtonSet::EMPTY; PERSON_COUNT]);
                let over = run.observe(&self.sandbox) || run.ticks >= MOST_WINDOW_TICKS;
                if !over {
                    self.running = Some(Running::Window(run));
                    return;
                }
                report.player_ticks = report.player_ticks.saturating_add(run.player_ticks);
                report.fights_started += 1;
                report.windows.push(*run);
                // Once every candidate is measured, the moves naming the windows found.
                if report.windows.len() == report.candidates.len() {
                    self.add_finisher_tasks(catalog, report);
                }
            }
            Running::Control(mut control) => {
                self.sandbox.tick(data, [ButtonSet::EMPTY; PERSON_COUNT]);
                let run = &mut control.run;
                let over = run.observe(&self.sandbox) || run.ticks >= MOST_WINDOW_TICKS;
                if !over {
                    self.running = Some(Running::Control(control));
                    return;
                }
                report.player_ticks = report.player_ticks.saturating_add(run.player_ticks);
                report.fights_started += 1;
                report.controls.push(*control);
            }
            Running::Finisher(mut press) => {
                let stance_before = Stance::of(self.sandbox.players[SUBJECT].state_type());
                let held = self.held_for(&mut press, catalog);
                self.sandbox.tick(data, [held, ButtonSet::EMPTY]);
                let finisher = &mut press.finisher;
                let over = finisher.run.observe(&self.sandbox);
                let me = &self.sandbox.players[SUBJECT];
                let in_its_state = me.state_number() == finisher.destination && me.state_owner == me.character;
                if finisher.came_out.is_none() && in_its_state {
                    finisher.came_out = Some(finisher.run.ticks);
                    finisher.stance = stance_before;
                }
                if finisher.first_button.is_none() && held != ButtonSet::EMPTY {
                    finisher.first_button = Some(finisher.run.ticks);
                }
                let ticks = finisher.run.ticks;
                // Followed for as long as the window ran with nobody doing anything, at least, so
                // that the two runs say alike how it ended when the move changed nothing.
                let unattended_ticks =
                    (report.unattended(finisher.window, finisher.placement)).map_or(0, |run| run.ticks);
                let ended = match finisher.came_out {
                    Some(at) => ticks - at >= FOLLOW_TICKS && ticks >= unattended_ticks,
                    None => (press.started && !press.pressing) || ticks >= PRESS_AFTER_TICKS + MOST_PRESS_TICKS,
                };
                if !(over || ended) {
                    self.running = Some(Running::Finisher(press));
                    return;
                }
                report.player_ticks = report.player_ticks.saturating_add(finisher.run.player_ticks);
                report.fights_started += 1;
                report.finishers.push(press.finisher);
            }
        }
    }

    /// What the measuring fighter holds on the next tick of `press`.
    fn held_for(&self, press: &mut Press, catalog: &MoveCatalog) -> ButtonSet {
        if press.finisher.run.ticks < PRESS_AFTER_TICKS || !press.pressing {
            return ButtonSet::EMPTY;
        }
        if !press.started {
            press.entry.start(press.finisher.move_index);
            press.started = true;
        }
        match press.entry.step(&self.sandbox.players[SUBJECT], catalog) {
            Some(held) => held,
            None => {
                press.pressing = false;
                ButtonSet::EMPTY
            }
        }
    }

    /// The tasks of the moves whose ways name each window found, from each placement those ways
    /// are tried from, the first way of a move for a placement standing for the rest; and before
    /// the first trial from a placement other than where the two stood, its control. The ways
    /// of moves that make an attack come first, as what can end a fight, then the rest, each in
    /// the catalog's order: the first [`MOST_FINISHER_TRIALS`] of them are tried, the rest counted
    /// as left out. Then, while trials are left, each tried way's far edge with its control,
    /// which run only if the way killed from its first; those there is no room for are counted
    /// apart. What is looked through to tell a task apart is bounded by the trials.
    fn add_finisher_tasks(&mut self, catalog: &MoveCatalog, report: &mut WindowReport) {
        let rest_state = report.rest_state;
        let mut trials = 0;
        let mut far_edges: Vec<Task> = Vec::new();
        for (candidate, state) in report.candidates.iter().enumerate() {
            let is_a_window = (report.windows.iter()).any(|run| run.window == *state && run.is_a_window(rest_state));
            if !is_a_window {
                continue;
            }
            let mut controlled: Vec<Placement> = Vec::new();
            for attacks_first in [true, false] {
                let mut current_move: Option<u16> = None;
                let mut placements_of_the_move: Vec<Placement> = Vec::new();
                for naming in catalog.ways_naming(*state) {
                    let makes_an_attack = catalog
                        .attack_of(&catalog.moves()[naming.move_index as usize])
                        .is_some();
                    if makes_an_attack != attacks_first {
                        continue;
                    }
                    if current_move != Some(naming.move_index) {
                        current_move = Some(naming.move_index);
                        placements_of_the_move.clear();
                    }
                    for placement in placements_for(naming.conditions) {
                        if placements_of_the_move.contains(&placement) {
                            continue;
                        }
                        if trials >= MOST_FINISHER_TRIALS {
                            report.left_out += 1;
                            continue;
                        }
                        trials += 1;
                        placements_of_the_move.push(placement);
                        if placement != Placement::WhereTheyStarted && !controlled.contains(&placement) {
                            controlled.push(placement);
                            self.tasks.push(Task::Control {
                                candidate,
                                placement,
                                far_edge_of: None,
                            });
                        }
                        self.tasks.push(Task::Finisher {
                            candidate,
                            move_index: naming.move_index,
                            way: naming.way,
                            placement,
                            at_the_far_edge: false,
                        });
                        if let Some(far) = far_edge_for(naming.conditions) {
                            far_edges.push(Task::Finisher {
                                candidate,
                                move_index: naming.move_index,
                                way: naming.way,
                                placement: far,
                                at_the_far_edge: true,
                            });
                        }
                    }
                }
            }
        }
        // The far edges, after every way's first trial, while there is room for them.
        for task in far_edges {
            let Task::Finisher {
                candidate,
                move_index,
                way,
                placement,
                ..
            } = task
            else {
                continue;
            };
            if trials >= MOST_FINISHER_TRIALS {
                report.far_edges_left_out += 1;
                continue;
            }
            trials += 1;
            self.tasks.push(Task::Control {
                candidate,
                placement,
                far_edge_of: Some(WayOf { move_index, way }),
            });
            self.tasks.push(task);
        }
    }

    /// Puts the fight back as it was when both stood ready, the opponent placed as `placement`
    /// says in front of the measuring fighter.
    fn put_back(&mut self, data: &FightData, placement: Placement) {
        self.sandbox.clone_from(&self.start);
        let axes = match placement {
            Placement::WhereTheyStarted => return,
            Placement::BetweenAxes(distance) => distance as f64,
            Placement::Touching => self.axes_for_bodies(data, 0.0),
            Placement::BetweenBodies(distance) => self.axes_for_bodies(data, distance as f64),
            Placement::AtTheScreensEdge => self.axes_to_the_screens_edge(data),
        };
        let me = &self.sandbox.players[SUBJECT];
        let x = if me.facing.is_left() {
            me.position.x - axes
        } else {
            me.position.x + axes
        };
        self.sandbox.players[DUMMY].position.x = x;
    }

    /// The distance between axes at which the opponent stands as far in front of the measuring
    /// fighter as the screen holds it: its back at the screen's edge on the side the measuring
    /// fighter faces, as the fight holds it on the screen.
    fn axes_to_the_screens_edge(&self, data: &FightData) -> f64 {
        let (screen_left, screen_right) = screen_limits(data, &self.sandbox.camera);
        let (me, them) = (&self.sandbox.players[SUBJECT], &self.sandbox.players[DUMMY]);
        let scale = (data.characters.get(them.character))
            .local_scale_in(data.game_width)
            .game_units_per_local();
        let back = scale * them.width.edge_back as f64;
        let edge = if me.facing.is_left() {
            screen_left as f64 + back
        } else {
            screen_right as f64 - back
        };
        (edge - me.position.x).abs()
    }

    /// Between the two axes, in game units.
    fn axes_distance(&self) -> f64 {
        (self.sandbox.players[DUMMY].position.x - self.sandbox.players[SUBJECT].position.x).abs()
    }

    /// The distance between axes at which the bodies are `bodies` apart, as the two stand now.
    fn axes_for_bodies(&self, data: &FightData, bodies: f64) -> f64 {
        self.axes_distance() - self.body_distance(data) + bodies
    }

    /// Between the two bodies' fronts, in game units.
    fn body_distance(&self, data: &FightData) -> f64 {
        let me = &self.sandbox.players[SUBJECT];
        let scale = (data.characters.get(me.character))
            .local_scale_in(data.game_width)
            .game_units_per_local();
        body_distance_x(me, scale, &self.sandbox.players[DUMMY], scale)
    }
}

/// Whether `player` stands idle and free.
fn stands_free(player: &Player) -> bool {
    player.has_control() && player.state_type() == StateType::Standing && player.move_type() == MoveType::Idle
}

/// Puts the player at `slot` of `sandbox` in state `number` of its own, between two ticks, as a
/// hit's `p2stateno` puts its target in a state of its own: the states it runs are its own
/// again, its previous state is the one it was in, the new one's `Time` starts at 0, and it has
/// no control. What the state's `[Statedef]` says (its type, physics, control, action,
/// velocities) is done as it first runs, on the next tick, after the negative states, as for a
/// hit. All else is left as it was: life, power, position, variables, explods, what it was last
/// hit by; and there is no hit, so nothing of a hit's damage, pause or `GetHitVar`s.
///
/// Leaving its control as it stood ready, as a `SelfState` does, was measured too: it gave the
/// same windows on every game measured, but read the being-hit states that set no control
/// themselves as giving control back at once.
pub fn put_in_own_state(sandbox: &mut FightState, data: &FightData, slot: usize, number: i32) {
    let player = &mut sandbox.players[slot];
    player.state_owner = player.character;
    let index = data.characters.get(player.character).states.index_of(number);
    player.cells[cell::PREVIOUS_STATE_NUMBER] = player.cells[cell::STATE_NUMBER];
    player.cells[cell::STATE_NUMBER] = number;
    player.cells[cell::TIME] = 0;
    player.cells[cell::STATE_TICKS] = 0;
    player.state_index = index;
    player.cells[cell::CONTROL] = 0;
}
