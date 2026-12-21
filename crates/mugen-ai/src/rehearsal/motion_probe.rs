//! [`MotionProbe`]: buttons pressed, as a person presses them, for the moves a character's
//! files don't say the buttons of.
//!
//! Some characters read their motions through a helper that never turns, and keep each step
//! as an explod: the catalog lists the entries that ask for those steps as unreached
//! ([`MoveCatalog::unreached`]). Before its moves are rehearsed, such a character is made to
//! press a short list of buttons, through the fight's own reading of them, so through its
//! helper, its commands and its explods: nothing sets a command or an explod. The list holds
//! nothing held, each button the command file reads by itself alone and with forward and with
//! back, the file's own commands of more than one step that end pressing something, and their
//! last frames alone, and the quarter circles forward and back with each button, at a person's
//! pace.
//!
//! Each press starts from where both stood ready, after a moment of nothing held, and the
//! player is watched from its last buttons for as long as the hands wait for a move. A press
//! that enters the state of an unreached entry finds a move when every press that leaves
//! something out, from the same start and on the same ticks, doesn't: nothing held, its
//! buttons alone, its last frame alone and its directions alone; when one of the entry's ways
//! held where the state was entered; when the same press enters it from the other side, the
//! two swapped; and when it still does after a walk and after a crouch. Every press counts
//! against an allowance of its own ([`PROBE_PLAYER_TICKS`](super::PROBE_PLAYER_TICKS)), in
//! the order of the list; what the allowance doesn't reach is said not to have been, never
//! found.

use std::collections::VecDeque;

use mugen_characters::{
    DistanceSpan, EnteredFrom, MoveCatalog, ProbeReport, ProbedEntry, ProbedFrom, ProbedMove, PROBED_QUIET_TICKS,
};
use mugen_commands::{CommandList, CommandNeed, InputRecipe, RecipeFrame};
use mugen_expressions::{cell, MoveType, StateType};
use mugen_input::{ButtonSet, PlayerButton};

use super::move_probe::{DUMMY, SUBJECT};
use super::{MOST_OPENING_TICKS, PROBE_PLAYER_TICKS, SETTLED_TICKS};
use mugen_fight::{body_distance_x, FightData, FightState, PERSON_COUNT};

/// A person's pace, as measured on characters that read motions this way: four ticks on each
/// direction of a motion, three on its buttons.
const DIRECTION_TICKS: u16 = 4;
const PRESS_TICKS: u16 = 3;
/// How long the player is watched for a state once its last buttons are let go: as long as
/// the hands wait for a move's state to show.
const LOOK_TICKS: usize = 4;
/// How long a walk forward and a crouch are held before a found move's buttons, to check that
/// it is still made after either, as a person makes it in a fight.
const WALK_TICKS: u16 = 8;
const CROUCH_TICKS: u16 = 8;

const FORWARD: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Right);
const BACK: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Left);
const DOWN: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Down);
const DIRECTIONS: [PlayerButton; 4] = [
    PlayerButton::Up,
    PlayerButton::Down,
    PlayerButton::Left,
    PlayerButton::Right,
];

/// Which fight a press starts from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum From {
    /// As it was when both stood ready.
    Ready,
    /// The same, the two swapped and settled.
    Swapped,
}

/// A state the player entered during a press, on its `tick`, and what it had as the tick
/// began: what the triggers that changed its state read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Seen {
    tick: usize,
    state: i32,
    from: EnteredFrom,
}

/// One press: what is held on each tick, and from which tick its player is watched.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Press {
    from: From,
    held: Vec<ButtonSet>,
    watch_from: usize,
    /// The tick its frames start on, after what is held before them.
    frames_from: usize,
}

impl Press {
    /// `frames`, from `from`, after nothing held for a moment, after `lead` and nothing held
    /// again when there is one, and watched for a while after.
    fn of(from: From, lead: &[RecipeFrame], frames: &[RecipeFrame]) -> Self {
        let mut held = vec![ButtonSet::EMPTY; PROBED_QUIET_TICKS as usize];
        if !lead.is_empty() {
            held.extend(ticks_of(lead));
            held.extend(std::iter::repeat_n(ButtonSet::EMPTY, PROBED_QUIET_TICKS as usize));
        }
        let frames_from = held.len();
        let last_ticks = frames.last().map_or(0, |frame| frame.ticks as usize);
        held.extend(ticks_of(frames));
        let watch_from = held.len() - last_ticks;
        held.extend(std::iter::repeat_n(ButtonSet::EMPTY, LOOK_TICKS));
        Self {
            from,
            held,
            watch_from,
            frames_from,
        }
    }
}

/// What each tick of `frames` holds.
fn ticks_of(frames: &[RecipeFrame]) -> impl Iterator<Item = ButtonSet> + '_ {
    frames
        .iter()
        .flat_map(|frame| std::iter::repeat_n(frame.held, frame.ticks as usize))
}

/// What a press from where both stood ready entered, kept to answer the same press, or one it
/// starts with, again.
struct Pressed {
    held: Vec<ButtonSet>,
    seen: Vec<Seen>,
    /// What the player had as its frames started.
    at_the_start: EnteredFrom,
}

/// A state of an unreached entry the run under way entered, and what is being made sure of it.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Candidate {
    state: i32,
    entries: Vec<ProbedFrom>,
    /// What became of it, once that is told.
    outcome: Option<ProbedEntry>,
}

/// How far the run under way has got.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    /// Its own buttons.
    Run,
    /// The presses that leave something out of them.
    Controls,
    /// Its buttons from the other side.
    OtherSide,
    /// Its buttons after a walk, and after a crouch.
    Checks,
}

/// The fight with the two swapped, as it is being made.
enum Swapped {
    NotMade,
    Settling {
        ticks: u32,
        quiet: u32,
        facing_left: bool,
    },
    Made(Box<FightState>),
    /// They never stood ready facing each other.
    Never,
}

/// What is being pressed now.
struct Pressing {
    press: Press,
    tick: usize,
    seen: Vec<Seen>,
    last_state: i32,
    at_the_start: Option<EnteredFrom>,
}

/// Buttons pressed for a character's unreached entries. See the module's notes.
pub(crate) struct MotionProbe {
    runs: Vec<Vec<RecipeFrame>>,
    next_run: usize,
    /// The run under way, how far it has got, and the presses it still has to make.
    run: Option<usize>,
    phase: Phase,
    to_press: VecDeque<Press>,
    candidates: Vec<Candidate>,
    pressing: Option<Pressing>,
    swapped: Swapped,
    /// What the last press it waited on entered.
    last_seen: Vec<Seen>,
    pressed: Vec<Pressed>,
    /// The states found so far, with the buttons that found each.
    found_with: Vec<(i32, ButtonSet)>,
    found: Vec<ProbedMove>,
    report: ProbeReport,
    /// Game units per unit of the rehearsed character's coordinates.
    scale: f64,
    cut_short: bool,
}

impl MotionProbe {
    /// The presses for the unreached entries of `catalog`, whose commands are `commands`; the
    /// rehearsed character's coordinates are `scale` game units each.
    pub fn new(catalog: &MoveCatalog, commands: &CommandList, scale: f64) -> Self {
        let runs = runs_for(commands);
        Self {
            report: ProbeReport {
                runs: runs.len() as u16,
                entries: vec![ProbedEntry::NotGotTo; catalog.unreached().len()],
                ..ProbeReport::default()
            },
            runs,
            next_run: 0,
            run: None,
            phase: Phase::Run,
            to_press: VecDeque::new(),
            candidates: Vec::new(),
            pressing: None,
            swapped: Swapped::NotMade,
            last_seen: Vec::new(),
            pressed: Vec::new(),
            found_with: Vec::new(),
            found: Vec::new(),
            scale,
            cut_short: false,
        }
    }

    /// Runs one tick of `sandbox`, put back to `start` before each press. False once there is
    /// nothing left to press, or no allowance for it.
    pub fn tick(
        &mut self,
        sandbox: &mut FightState,
        start: &FightState,
        data: &FightData,
        catalog: &MoveCatalog,
        commands: &CommandList,
    ) -> bool {
        loop {
            let settling = matches!(self.swapped, Swapped::Settling { .. });
            if settling && self.report.player_ticks >= PROBE_PLAYER_TICKS {
                self.swapped = Swapped::NotMade;
                self.cut_short = true;
                self.finish_run(ProbedEntry::Unverified);
                return false;
            }
            if self.pressing.is_some() || settling {
                self.run_tick(sandbox, data);
                return true;
            }
            if let Some(press) = self.to_press.pop_front() {
                if self.report.player_ticks >= PROBE_PLAYER_TICKS {
                    self.cut_short = true;
                    self.finish_run(ProbedEntry::Unverified);
                    return false;
                }
                self.start_press(press, sandbox, start);
                continue;
            }
            if !self.go_on(catalog, commands) {
                return false;
            }
        }
    }

    /// What it has spent so far, in player-ticks.
    pub fn player_ticks(&self) -> u32 {
        self.report.player_ticks
    }

    /// What was found, and what pressing came to.
    pub fn finish(mut self) -> (Vec<ProbedMove>, ProbeReport) {
        let everything_pressed = !self.cut_short && self.next_run >= self.runs.len();
        for entry in &mut self.report.entries {
            if *entry == ProbedEntry::NotGotTo && everything_pressed {
                *entry = ProbedEntry::PressedNotEntered;
            }
        }
        (self.found, self.report)
    }

    /// Takes in what the presses queued last entered and queues what follows from them, or
    /// starts on the next run. False when the list is through, or no allowance is left for
    /// the next run.
    fn go_on(&mut self, catalog: &MoveCatalog, commands: &CommandList) -> bool {
        let Some(run) = self.run else {
            if self.next_run >= self.runs.len() {
                return false;
            }
            if self.report.player_ticks >= PROBE_PLAYER_TICKS {
                self.cut_short = true;
                return false;
            }
            self.run = Some(self.next_run);
            self.next_run += 1;
            self.report.runs_pressed += 1;
            self.phase = Phase::Run;
            self.candidates.clear();
            let own = Press::of(From::Ready, &[], &self.runs[self.next_run - 1]);
            if self.pressed_for(&own).is_none() {
                self.to_press.push_back(own);
            }
            return true;
        };
        let frames = self.runs[run].clone();
        match self.phase {
            Phase::Run => {
                self.take_in_the_run(&frames, catalog);
                if self.candidates.is_empty() {
                    self.run = None;
                    return true;
                }
                self.phase = Phase::Controls;
                for control in controls_of(&frames) {
                    if self.pressed_for(&control).is_none() {
                        self.to_press.push_back(control);
                    }
                }
            }
            Phase::Controls => {
                for control in controls_of(&frames) {
                    let entered = self.answer(&control).unwrap_or_default();
                    for candidate in self.open_candidates() {
                        if entered.contains(&candidate.state) {
                            candidate.outcome = Some(ProbedEntry::EnteredByAControl);
                        }
                    }
                }
                if self.open_candidates().next().is_none() {
                    self.finish_run(ProbedEntry::Unverified);
                    return true;
                }
                self.phase = Phase::OtherSide;
                self.to_press.push_back(Press::of(From::Swapped, &[], &frames));
            }
            Phase::OtherSide => {
                let watch_from = Press::of(From::Swapped, &[], &frames).watch_from;
                let seen = std::mem::take(&mut self.last_seen);
                for candidate in self.open_candidates() {
                    let entered = (seen.iter()).any(|seen| seen.tick >= watch_from && seen.state == candidate.state);
                    if !entered {
                        candidate.outcome = Some(ProbedEntry::OneSideOnly);
                    }
                }
                if self.open_candidates().next().is_none() {
                    self.finish_run(ProbedEntry::Unverified);
                    return true;
                }
                self.phase = Phase::Checks;
                for lead in [walk(), crouch()] {
                    let check = Press::of(From::Ready, &lead, &frames);
                    if self.pressed_for(&check).is_none() {
                        self.to_press.push_back(check);
                    }
                }
            }
            Phase::Checks => {
                let walked = self
                    .answer(&Press::of(From::Ready, &walk(), &frames))
                    .unwrap_or_default();
                let crouched = self
                    .answer(&Press::of(From::Ready, &crouch(), &frames))
                    .unwrap_or_default();
                for place in 0..self.candidates.len() {
                    if self.candidates[place].outcome.is_some() {
                        continue;
                    }
                    let state = self.candidates[place].state;
                    if walked.contains(&state) && crouched.contains(&state) {
                        self.found_one(place, &frames, commands);
                    } else {
                        self.candidates[place].outcome = Some(ProbedEntry::FailsAfterWalkingOrCrouching);
                    }
                }
                self.finish_run(ProbedEntry::Unverified);
            }
        }
        true
    }

    fn open_candidates(&mut self) -> impl Iterator<Item = &mut Candidate> {
        self.candidates
            .iter_mut()
            .filter(|candidate| candidate.outcome.is_none())
    }

    /// Takes in what the run's own press entered: a candidate for each state of an unreached
    /// entry it entered once its last buttons went in, where one of the entry's ways held, and
    /// that wasn't found with the same buttons before.
    fn take_in_the_run(&mut self, frames: &[RecipeFrame], catalog: &MoveCatalog) {
        let own = Press::of(From::Ready, &[], frames);
        let Some(pressed) = self.pressed_for(&own) else {
            return;
        };
        let at_the_start = pressed.at_the_start;
        let seen: Vec<Seen> = (pressed.seen.iter())
            .filter(|seen| (own.watch_from..own.held.len()).contains(&seen.tick))
            .copied()
            .collect();
        let buttons = last_buttons(frames);
        // A press that is only its buttons is the press of its buttons alone: it is what the
        // others are told against, and finds nothing itself.
        let only_buttons = frames.len() == 1 && frames[0].held == buttons;
        let mut candidates: Vec<Candidate> = Vec::new();
        for seen in seen {
            if candidates.iter().any(|candidate| candidate.state == seen.state) {
                continue;
            }
            let mut entries = Vec::new();
            for (place, entry) in catalog.unreached().iter().enumerate() {
                if entry.profile.state != seen.state {
                    continue;
                }
                let held_when_entered = catalog.unreached_ways_held(place as u16, &seen.from);
                let held_at_the_start = catalog.unreached_ways_held(place as u16, &at_the_start);
                if held_when_entered != 0 {
                    entries.push(ProbedFrom {
                        entry: place as u16,
                        held_at_the_start,
                        held_when_entered,
                    });
                } else {
                    raise(&mut self.report.entries[place], ProbedEntry::EnteredWhereNoWayHeld);
                }
            }
            if entries.is_empty() || self.found_with.contains(&(seen.state, buttons)) {
                continue;
            }
            candidates.push(Candidate {
                state: seen.state,
                outcome: only_buttons.then_some(ProbedEntry::EnteredByAControl),
                entries,
            });
        }
        self.candidates = candidates;
        if self.open_candidates().next().is_none() {
            self.finish_run(ProbedEntry::Unverified);
        }
    }

    /// The candidate at `place` was made from both sides, after a walk and after a crouch: a
    /// move is found.
    fn found_one(&mut self, place: usize, frames: &[RecipeFrame], commands: &CommandList) {
        let candidate = &mut self.candidates[place];
        candidate.outcome = Some(ProbedEntry::Found);
        let recipe = InputRecipe {
            frames: frames.to_vec(),
        };
        let made = commands.names_true_after(&recipe);
        let commands_made = (made.iter().enumerate())
            .filter(|(_, made)| **made)
            .map(|(name, _)| name as u16)
            .collect();
        self.found_with.push((candidate.state, last_buttons(frames)));
        self.found.push(ProbedMove {
            state: candidate.state,
            frames: frames.to_vec(),
            entries: candidate.entries.clone(),
            commands_made,
        });
    }

    /// The run under way is over: what is left open of it is `open`.
    fn finish_run(&mut self, open: ProbedEntry) {
        let candidates = std::mem::take(&mut self.candidates);
        for mut candidate in candidates {
            candidate.outcome.get_or_insert(open);
            self.settle(&candidate);
        }
        self.run = None;
        self.to_press.clear();
    }

    /// Writes what became of `candidate` against each entry it may be.
    fn settle(&mut self, candidate: &Candidate) {
        let outcome = candidate.outcome.unwrap_or(ProbedEntry::Unverified);
        for from in &candidate.entries {
            raise(&mut self.report.entries[from.entry as usize], outcome);
        }
    }

    /// The states `press` entered once watched, when a press from where both stood ready that
    /// starts with it was made: the same buttons, on the same ticks, from the same start.
    fn answer(&self, press: &Press) -> Option<Vec<i32>> {
        let pressed = self.pressed_for(press)?;
        let seen = pressed
            .seen
            .iter()
            .filter(|seen| (press.watch_from..press.held.len()).contains(&seen.tick));
        Some(seen.map(|seen| seen.state).collect())
    }

    /// A press made from where both stood ready that starts with `press`.
    fn pressed_for(&self, press: &Press) -> Option<&Pressed> {
        (self.pressed.iter()).find(|pressed| press.from == From::Ready && pressed.held.starts_with(&press.held))
    }

    fn start_press(&mut self, press: Press, sandbox: &mut FightState, start: &FightState) {
        match press.from {
            From::Ready => sandbox.clone_from(start),
            From::Swapped => match &self.swapped {
                Swapped::Made(swapped) => sandbox.clone_from(swapped),
                Swapped::NotMade | Swapped::Settling { .. } => {
                    // The two are swapped and waited on first, once: the press waits for it.
                    sandbox.clone_from(start);
                    let mine = sandbox.players[SUBJECT].position.x;
                    let theirs = sandbox.players[DUMMY].position.x;
                    sandbox.players[SUBJECT].position.x = theirs;
                    sandbox.players[DUMMY].position.x = mine;
                    self.swapped = Swapped::Settling {
                        ticks: 0,
                        quiet: 0,
                        facing_left: start.players[SUBJECT].facing.is_left(),
                    };
                    self.to_press.push_front(press);
                    return;
                }
                Swapped::Never => {
                    self.finish_run(ProbedEntry::Unverified);
                    return;
                }
            },
        }
        self.report.presses += 1;
        let last_state = sandbox.players[SUBJECT].state_number();
        self.pressing = Some(Pressing {
            press,
            tick: 0,
            seen: Vec::new(),
            last_state,
            at_the_start: None,
        });
    }

    /// One tick of what is being pressed, or of the two settling once swapped.
    fn run_tick(&mut self, sandbox: &mut FightState, data: &FightData) {
        if let Swapped::Settling {
            ticks,
            quiet,
            facing_left,
        } = self.swapped
        {
            self.count_tick(sandbox, data, [ButtonSet::EMPTY; PERSON_COUNT]);
            let turned = sandbox.players[SUBJECT].facing.is_left() != facing_left;
            let quiet = if both_ready(sandbox) && turned { quiet + 1 } else { 0 };
            self.swapped = if quiet >= SETTLED_TICKS {
                Swapped::Made(Box::new(sandbox.clone()))
            } else if ticks + 1 >= MOST_OPENING_TICKS {
                Swapped::Never
            } else {
                Swapped::Settling {
                    ticks: ticks + 1,
                    quiet,
                    facing_left,
                }
            };
            return;
        }
        let Some(mut pressing) = self.pressing.take() else {
            return;
        };
        let from = self.entered_from(sandbox);
        if pressing.tick == pressing.press.frames_from {
            pressing.at_the_start = Some(from);
        }
        let facing_left = sandbox.players[SUBJECT].facing.is_left();
        let mine = pressing.press.held[pressing.tick].relative_to_facing(facing_left);
        self.count_tick(sandbox, data, [mine, ButtonSet::EMPTY]);
        let me = &sandbox.players[SUBJECT];
        let state = me.state_number();
        if me.state_owner == me.character && state != pressing.last_state {
            // One entered and left on the same tick shows as the state before this one.
            let passed = me.cells[cell::PREVIOUS_STATE_NUMBER];
            for entered in [passed, state] {
                if entered != pressing.last_state && !pressing.seen.iter().any(|seen| seen.state == entered) {
                    pressing.seen.push(Seen {
                        tick: pressing.tick,
                        state: entered,
                        from,
                    });
                }
            }
        }
        pressing.last_state = state;
        pressing.tick += 1;
        if pressing.tick < pressing.press.held.len() {
            self.pressing = Some(pressing);
            return;
        }
        let at_the_start = pressing.at_the_start.unwrap_or(from);
        if pressing.press.from == From::Ready && !self.pressed.iter().any(|pressed| pressed.held == pressing.press.held)
        {
            self.pressed.push(Pressed {
                held: pressing.press.held,
                seen: pressing.seen.clone(),
                at_the_start,
            });
        }
        self.last_seen = pressing.seen;
    }

    fn count_tick(&mut self, sandbox: &mut FightState, data: &FightData, held: [ButtonSet; PERSON_COUNT]) {
        sandbox.tick(data, held);
        self.report.ticks += 1;
        self.report.player_ticks += sandbox.players.in_use().count() as u32;
    }

    /// What the rehearsed player has now, as the next tick's triggers read it.
    fn entered_from(&self, sandbox: &FightState) -> EnteredFrom {
        let me = &sandbox.players[SUBJECT];
        let dummy = &sandbox.players[DUMMY];
        let bodies = body_distance_x(me, self.scale, dummy, self.scale);
        let axes = (dummy.position.x - me.position.x) * me.facing.sign() as f64;
        let span = |distance: f64| DistanceSpan {
            least: distance.floor() as i32,
            most: distance.ceil() as i32,
        };
        EnteredFrom {
            state_type: me.state_type(),
            control: me.has_control(),
            power: me.power(),
            state: me.state_number(),
            time: me.time(),
            between_bodies: span(bodies),
            between_axes: span(axes),
        }
    }
}

/// Puts `outcome` in `kept` when it says more of the entry than what is there.
fn raise(kept: &mut ProbedEntry, outcome: ProbedEntry) {
    if rank(outcome) > rank(*kept) {
        *kept = outcome;
    }
}

/// How much an outcome says of an entry: a move found says the most.
fn rank(outcome: ProbedEntry) -> u8 {
    match outcome {
        ProbedEntry::NotGotTo => 0,
        ProbedEntry::PressedNotEntered => 1,
        ProbedEntry::EnteredWhereNoWayHeld => 2,
        ProbedEntry::EnteredByAControl => 3,
        ProbedEntry::OneSideOnly => 4,
        ProbedEntry::FailsAfterWalkingOrCrouching => 5,
        ProbedEntry::Unverified => 6,
        ProbedEntry::Found => 7,
    }
}

fn both_ready(sandbox: &FightState) -> bool {
    sandbox.is_fought()
        && sandbox.players.roots().iter().all(|player| {
            player.has_control() && player.state_type() == StateType::Standing && player.move_type() == MoveType::Idle
        })
}

fn walk() -> [RecipeFrame; 1] {
    [RecipeFrame {
        held: FORWARD,
        ticks: WALK_TICKS,
    }]
}

fn crouch() -> [RecipeFrame; 1] {
    [RecipeFrame {
        held: DOWN,
        ticks: CROUCH_TICKS,
    }]
}

/// The buttons the last frame of `frames` presses, without its directions.
fn last_buttons(frames: &[RecipeFrame]) -> ButtonSet {
    let held = frames.last().map_or(ButtonSet::EMPTY, |frame| frame.held);
    held.difference(held.only(&DIRECTIONS))
}

/// The presses that leave something out of `frames`, on the same ticks: nothing held, its
/// buttons alone, its last frame alone and its directions alone. Each is left out where it is
/// `frames` itself, but its buttons alone, which a press of nothing but its buttons is.
fn controls_of(frames: &[RecipeFrame]) -> Vec<Press> {
    let Some((last, before)) = frames.split_last() else {
        return Vec::new();
    };
    let ticks_before: u16 = before.iter().map(|frame| frame.ticks).sum();
    let at_the_end = |held: ButtonSet| {
        let mut padded = Vec::new();
        if ticks_before > 0 {
            padded.push(RecipeFrame {
                held: ButtonSet::EMPTY,
                ticks: ticks_before,
            });
        }
        padded.push(RecipeFrame {
            held,
            ticks: last.ticks,
        });
        padded
    };
    let directions: Vec<RecipeFrame> = (frames.iter())
        .map(|frame| RecipeFrame {
            held: frame.held.only(&DIRECTIONS),
            ticks: frame.ticks,
        })
        .collect();
    let own = Press::of(From::Ready, &[], frames);
    let mut controls: Vec<Press> = Vec::new();
    let candidates = [
        (at_the_end(ButtonSet::EMPTY), false),
        (at_the_end(last_buttons(frames)), true),
        (at_the_end(last.held), false),
        (directions, false),
    ];
    for (control, even_if_itself) in candidates {
        let press = Press::of(From::Ready, &[], &control);
        if (press != own || even_if_itself) && !controls.contains(&press) {
            controls.push(press);
        }
    }
    controls
}

/// The list of what is pressed for a character whose commands are `commands`, in order: see
/// the module's notes.
fn runs_for(commands: &CommandList) -> Vec<Vec<RecipeFrame>> {
    let frame = |held: ButtonSet, ticks: u16| RecipeFrame { held, ticks };
    let buttons: Vec<ButtonSet> = (commands.buttons_pressed_alone().into_iter())
        .filter(|buttons| buttons.bits().count_ones() == 1)
        .collect();
    let mut runs: Vec<Vec<RecipeFrame>> = vec![vec![frame(ButtonSet::EMPTY, PRESS_TICKS)]];
    for button in &buttons {
        for direction in [ButtonSet::EMPTY, FORWARD, BACK] {
            runs.push(vec![frame(button.union(direction), PRESS_TICKS)]);
        }
    }
    for name in 0..commands.names().len() {
        let need = CommandNeed {
            name: name as u16,
            wanted: true,
        };
        // A release lets go of what it pressed, and presses nothing more.
        let more_than_one_step = |recipe: &InputRecipe| recipe.frames.len() > 1 && !recipe.held_at_the_end().is_empty();
        let Some(recipe) = commands.input_recipe(&[need]).filter(more_than_one_step) else {
            continue;
        };
        let last = *recipe
            .frames
            .last()
            .unwrap_or_else(|| unreachable!("more than one frame"));
        runs.push(recipe.frames);
        runs.push(vec![last]);
    }
    let down_forward = DOWN.union(FORWARD);
    let down_back = DOWN.union(BACK);
    for button in &buttons {
        runs.push(vec![
            frame(DOWN, DIRECTION_TICKS),
            frame(down_forward, DIRECTION_TICKS),
            frame(FORWARD.union(*button), PRESS_TICKS),
        ]);
        runs.push(vec![
            frame(DOWN, DIRECTION_TICKS),
            frame(down_back, DIRECTION_TICKS),
            frame(BACK.union(*button), PRESS_TICKS),
        ]);
    }
    let mut unique: Vec<Vec<RecipeFrame>> = Vec::new();
    for run in runs {
        if !unique.contains(&run) {
            unique.push(run);
        }
    }
    unique
}
