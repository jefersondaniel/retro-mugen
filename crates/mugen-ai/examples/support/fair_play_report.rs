//! What a match showed of fair play: how much a computer player repeated itself, and how much
//! the other side got to play.
//!
//! Both are read as the screen shows them, by whoever measures, and nothing here reaches a
//! computer player. A computer player may not start one attack a third time within the ticks
//! a start counts for, nor something fired a fourth ([`RestRule::FAIR`]): the starts are
//! counted here from what its player is seen to go into, apart from the computer player's own
//! count of them, so that the rule is checked and not taken on trust. A start is its computer
//! player's where its hands held a button as the state was entered, or pressed one within
//! [`PRESS_REACH_TICKS`] before: a character's own states going from one to another with
//! nothing pressed are its own doing. What every entry would count is kept beside it.
//!
//! The other side got to play as far as its player had *opportunities*: it started an attack
//! while free, or went some way toward its opponent while free. A *lock-out* is fought time
//! without one, from a round's start and up to its end as well as between two. Free is in
//! control and neither hit nor guarding, so what pins a player counts for as long as it pins,
//! whoever made it and whenever. Nothing is forecast of what is about to hit: an opportunity
//! taken is one, whatever arrives afterwards.
//!
//! A rule that rests attacks could leave a computer player standing until its attack is back.
//! So what it chose at each decision is counted too, those where something rested apart from
//! the others: an attack, getting about, guarding or backing off, or waiting. A player that
//! waits more with an attack resting than without is one the rule has stopped.

use mugen_ai::{Action, AttackStart, ComputerPlayer, RestRule};
use mugen_characters::MoveCatalog;
use mugen_expressions::{MoveType, StateType};
use mugen_fight::{is_common_guard_state, Player};
use mugen_input::{ButtonSet, PlayerButton};

/// How far toward its opponent a free player goes for that to be an opportunity taken, in
/// game units: an eighth of a screen 640 wide.
const ADVANCE: f64 = 80.0;
/// A free stretch this long is sustained freedom: a second.
const SUSTAINED_TICKS: u32 = 60;
/// How many ticks before a state is entered a button newly pressed still counts as what entered
/// it: a press goes in on one tick and its state is entered on the next, or a tick or two later
/// where a freeze or a change of state in between holds it (the classification of third starts found
/// none further).
const PRESS_REACH_TICKS: u32 = 3;
/// The directions of what is held, which press nothing by themselves.
const DIRECTIONS: ButtonSet = ButtonSet::EMPTY
    .with(PlayerButton::Up)
    .with(PlayerButton::Down)
    .with(PlayerButton::Left)
    .with(PlayerButton::Right);
/// A lock-out longer than a start counts for is one the rule should have relieved.
const LONG_LOCK_OUT: u32 = RestRule::FAIR.rested_for as u32;

/// One attack a computer player was seen to start.
#[derive(Clone, Copy)]
struct SeenStart {
    tick: u32,
    start: AttackStart,
    /// Its hands held a button as its state was entered, or pressed one just before.
    pressed: bool,
}

/// What is watched of one side of a match: the attacks its computer player starts, and the
/// opportunities its player has.
#[derive(Default)]
struct SideWatch {
    last_state: i32,
    last_state_time: i32,
    /// What its hands held on the tick before, and the last tick they pressed a button anew.
    last_held: ButtonSet,
    last_new_press: Option<u32>,
    decisions: u32,
    starts: Vec<SeenStart>,
    was_free: bool,
    was_attacking: bool,
    last_x: f64,
    advanced: f64,
    free_stretch: u32,
    since_opportunity: u32,
    in_a_round: bool,
    report: FairPlay,
}

/// What one side of a match, or of many added up, showed.
#[derive(Clone, Copy, Default)]
pub struct FairPlay {
    /// The attacks its computer player started, and those of them that were the attack it
    /// started most in its match.
    pub starts: u32,
    pub starts_of_the_most_started: u32,
    /// The most times running it started one attack, and the most starts of one attack, and
    /// of things fired, within the ticks a start counts for.
    pub longest_run: u32,
    pub most_at_once: u32,
    pub most_ranged_at_once: u32,
    /// Starts of its computer player's that [`RestRule::FAIR`] refuses.
    pub starts_over_the_rule: u32,
    /// The same, counted over every entry of an attack's state, whatever entered it: what was
    /// counted before third starts were classified, kept to be read beside the other for a step.
    pub starts_over_the_rule_by_entries: u32,
    /// Of those, the ones of an attack already started over the rule within the ticks a start
    /// counts for: the rule broken again inside one rest, rather than once now and then. Printed
    /// on the match's summary line, not among the result columns.
    pub repeats_over_the_rule: u32,
    /// What it chose at the decisions at which an attack rested, and at the others.
    pub resting: Choices,
    pub otherwise: Choices,
    /// The fought ticks of its player, its opportunities, its longest lock-out, the ticks it
    /// spent in lock-outs longer than a start counts for, and the ticks of its free stretches
    /// of a second or more.
    pub fought_ticks: u32,
    pub opportunities: u32,
    pub longest_lock_out: u32,
    /// Summed over matches, for a mean: each match's longest lock-out.
    pub longest_lock_outs_summed: u32,
    pub locked_out_ticks: u32,
    pub sustained_free_ticks: u32,
}

impl FairPlay {
    /// Adds what another match showed.
    pub fn add(&mut self, other: &FairPlay) {
        self.starts += other.starts;
        self.starts_of_the_most_started += other.starts_of_the_most_started;
        self.longest_run = self.longest_run.max(other.longest_run);
        self.most_at_once = self.most_at_once.max(other.most_at_once);
        self.most_ranged_at_once = self.most_ranged_at_once.max(other.most_ranged_at_once);
        self.starts_over_the_rule += other.starts_over_the_rule;
        self.starts_over_the_rule_by_entries += other.starts_over_the_rule_by_entries;
        self.repeats_over_the_rule += other.repeats_over_the_rule;
        self.resting.add(&other.resting);
        self.otherwise.add(&other.otherwise);
        self.fought_ticks += other.fought_ticks;
        self.opportunities += other.opportunities;
        self.longest_lock_out = self.longest_lock_out.max(other.longest_lock_out);
        self.longest_lock_outs_summed += other.longest_lock_outs_summed;
        self.locked_out_ticks += other.locked_out_ticks;
        self.sustained_free_ticks += other.sustained_free_ticks;
    }
}

/// What a computer player chose, over some of its decisions: an attack, getting about (walking
/// in, a jump, a dash, a change of mode), guarding (which is also how it walks back), or
/// waiting.
#[derive(Clone, Copy, Default)]
pub struct Choices {
    pub decisions: u32,
    pub attacked: u32,
    pub moved: u32,
    pub guarded: u32,
    pub waited: u32,
    /// Of the times it waited, those decided off the floor: on the arc of a jump with
    /// nothing worth doing up there, which isn't standing still.
    pub waited_aloft: u32,
}

impl Choices {
    pub fn add(&mut self, other: &Choices) {
        self.decisions += other.decisions;
        self.attacked += other.attacked;
        self.moved += other.moved;
        self.guarded += other.guarded;
        self.waited += other.waited;
        self.waited_aloft += other.waited_aloft;
    }

    /// The times it chose to wait with its feet on the floor.
    pub fn waited_on_the_floor(&self) -> u32 {
        self.waited - self.waited_aloft
    }

    fn note(&mut self, action: Action, catalog: &MoveCatalog, aloft: bool) {
        self.decisions += 1;
        self.waited_aloft += (action == Action::Wait && aloft) as u32;
        match action {
            Action::Wait => self.waited += 1,
            Action::GuardBack | Action::GuardLow => self.guarded += 1,
            Action::Move(_) if AttackStart::of_catalog(action, catalog).is_some() => self.attacked += 1,
            _ => self.moved += 1,
        }
    }

    /// The four shares in a hundred, as a line reads them, with how much of the waiting was
    /// done with its feet on the floor.
    pub fn line(&self) -> String {
        let of = |part: u32| part as u64 * 100 / self.decisions.max(1) as u64;
        format!(
            "attacked {:>2}%, moved {:>2}%, guarded {:>2}%, waited {:>2}% ({:>2}% on the floor)",
            of(self.attacked),
            of(self.moved),
            of(self.guarded),
            of(self.waited),
            of(self.waited_on_the_floor())
        )
    }

    /// The numbers themselves, in the order of its fields.
    pub fn columns(&self) -> [u32; 5] {
        [self.decisions, self.attacked, self.moved, self.guarded, self.waited]
    }
}

/// Watches a match for what [`FairPlay`] counts, each side apart.
#[derive(Default)]
pub struct FairPlayWatch {
    sides: [SideWatch; 2],
}

impl FairPlayWatch {
    /// One tick of the match is over. `players` are the two sides' root players, `computers`
    /// their computer players where the computer plays them, `catalogs` their characters'
    /// moves, `held` what each side's hands held on it, `tick` the fight's, and `fought`
    /// whether a round is being fought.
    pub fn watch(
        &mut self,
        players: [&Player; 2],
        computers: [Option<&ComputerPlayer>; 2],
        catalogs: [&MoveCatalog; 2],
        held: [ButtonSet; 2],
        tick: u32,
        fought: bool,
    ) {
        for side in 0..2 {
            let watch = &mut self.sides[side];
            if let Some(computer) = computers[side] {
                watch.see_held(held[side], tick);
                watch.see_starts(players[side], catalogs[side], held[side], tick, fought);
                watch.see_decision(computer, players[side], catalogs[side]);
            }
            watch.see_opportunities(players[side], players[1 - side], fought);
        }
    }

    /// What `side`'s computer player started, and what the other side's player got to do
    /// against it: the two halves of what is asked of that computer player.
    pub fn of(&self, side: usize) -> FairPlay {
        let mut report = self.sides[side].starts_report();
        let mine = &self.sides[side].report;
        report.resting = mine.resting;
        report.otherwise = mine.otherwise;
        let theirs = self.sides[1 - side].closed();
        report.fought_ticks = theirs.fought_ticks;
        report.opportunities = theirs.opportunities;
        report.longest_lock_out = theirs.longest_lock_out;
        report.longest_lock_outs_summed = theirs.longest_lock_out;
        report.locked_out_ticks = theirs.locked_out_ticks;
        report.sustained_free_ticks = theirs.sustained_free_ticks;
        report
    }
}

/// Whether `seen` is a start [`RestRule::FAIR`] refuses, with `of_one` starts of its attack and
/// `ranged` of things fired within the ticks a start counts for, itself among them.
fn over_the_rule(seen: &SeenStart, of_one: u32, ranged: u32) -> bool {
    let rule = RestRule::FAIR;
    of_one > rule.most_starts as u32 || seen.start.ranged && ranged > rule.most_ranged_starts as u32
}

impl SideWatch {
    /// Takes note of an attack `player` is seen to go into on this tick: the state of an
    /// attack its buttons lead to, entered from another state or again from itself. Nothing
    /// is asked of its computer player, so a start that one never heard of is seen too.
    /// Takes note of what its hands hold on this tick: a button among it that wasn't held on
    /// the tick before was pressed now.
    fn see_held(&mut self, held: ButtonSet, tick: u32) {
        let buttons = |held: ButtonSet| held.difference(DIRECTIONS);
        if !buttons(held).difference(buttons(self.last_held)).is_empty() {
            self.last_new_press = Some(tick);
        }
        self.last_held = held;
    }

    fn see_starts(&mut self, player: &Player, catalog: &MoveCatalog, held: ButtonSet, tick: u32, fought: bool) {
        let (state, time) = (player.state_number(), player.time());
        let entered = state != self.last_state || time < self.last_state_time;
        self.last_state = state;
        self.last_state_time = time;
        if !(entered && fought && player.state_owner == player.character) {
            return;
        }
        if let Some(start) = AttackStart::of_state(state, catalog) {
            let holds_a_button = !held.difference(DIRECTIONS).is_empty();
            let pressed_lately = self
                .last_new_press
                .is_some_and(|pressed| tick - pressed <= PRESS_REACH_TICKS);
            let pressed = holds_a_button || pressed_lately;
            self.starts.push(SeenStart { tick, start, pressed });
        }
    }

    /// Takes note of what `computer` chose for `player`, when it decided on this tick.
    fn see_decision(&mut self, computer: &ComputerPlayer, player: &Player, catalog: &MoveCatalog) {
        let decisions = computer.counters.decisions;
        if decisions == self.decisions {
            return;
        }
        self.decisions = decisions;
        let decision = computer.notes().decision;
        let choices = if decision.rested.is_anything() {
            &mut self.report.resting
        } else {
            &mut self.report.otherwise
        };
        let aloft = player.state_type() == StateType::Air;
        choices.note(decision.plan.action, catalog, aloft);
    }

    /// What the starts seen come to.
    fn starts_report(&self) -> FairPlay {
        let rule = RestRule::FAIR;
        let window = rule.rested_for as u32;
        let mut report = FairPlay {
            starts: self.starts.len() as u32,
            ..FairPlay::default()
        };
        let mut run = 0;
        let mut over: Vec<SeenStart> = Vec::new();
        for (place, seen) in self.starts.iter().enumerate() {
            let state = seen.start.state;
            let of_it = self.starts.iter().filter(|other| other.start.state == state).count() as u32;
            report.starts_of_the_most_started = report.starts_of_the_most_started.max(of_it);
            run = match place.checked_sub(1).map(|before| self.starts[before].start.state) {
                Some(before) if before == state => run + 1,
                _ => 1,
            };
            report.longest_run = report.longest_run.max(run);
            // With this one, how many count at once.
            let counting = |other: &&SeenStart| seen.tick - other.tick < window;
            let earlier = self.starts[..=place].iter().filter(counting);
            let of_one = earlier.clone().filter(|other| other.start.state == state).count() as u32;
            let ranged = earlier.filter(|other| other.start.ranged).count() as u32;
            report.most_at_once = report.most_at_once.max(of_one);
            if seen.start.ranged {
                report.most_ranged_at_once = report.most_ranged_at_once.max(ranged);
            }
            report.starts_over_the_rule_by_entries += over_the_rule(seen, of_one, ranged) as u32;
            // And of those its computer player started, only them.
            if !seen.pressed {
                continue;
            }
            let pressed = self.starts[..=place]
                .iter()
                .filter(counting)
                .filter(|other| other.pressed);
            let of_one = pressed.clone().filter(|other| other.start.state == state).count() as u32;
            let ranged = pressed.filter(|other| other.start.ranged).count() as u32;
            if over_the_rule(seen, of_one, ranged) {
                report.starts_over_the_rule += 1;
                let again = over
                    .iter()
                    .any(|other| other.start.state == state && seen.tick - other.tick < window);
                report.repeats_over_the_rule += again as u32;
                over.push(*seen);
            }
        }
        report
    }

    /// One tick of `me` against `other`.
    fn see_opportunities(&mut self, me: &Player, other: &Player, fought: bool) {
        if !fought {
            self.end_round();
            return;
        }
        self.in_a_round = true;
        self.report.fought_ticks += 1;
        self.since_opportunity += 1;
        let attacking = me.move_type() == MoveType::Attack;
        let guarding = is_common_guard_state(me.state_number());
        let free = me.has_control() && me.move_type() != MoveType::BeingHit && !guarding;
        let toward = if other.position.x >= me.position.x { 1.0 } else { -1.0 };
        let mut taken = attacking && !self.was_attacking && self.was_free;
        if free && self.was_free {
            self.advanced += (me.position.x - self.last_x) * toward;
            if self.advanced >= ADVANCE {
                taken = true;
            }
        }
        if free {
            self.free_stretch += 1;
        } else {
            self.end_free_stretch();
        }
        if taken {
            self.end_lock_out();
            self.report.opportunities += 1;
        }
        self.was_free = free;
        self.was_attacking = attacking;
        self.last_x = me.position.x;
    }

    fn end_free_stretch(&mut self) {
        if self.free_stretch >= SUSTAINED_TICKS {
            self.report.sustained_free_ticks += self.free_stretch;
        }
        self.free_stretch = 0;
        self.advanced = 0.0;
    }

    fn end_lock_out(&mut self) {
        let lock_out = std::mem::take(&mut self.since_opportunity);
        self.report.longest_lock_out = self.report.longest_lock_out.max(lock_out);
        if lock_out > LONG_LOCK_OUT {
            self.report.locked_out_ticks += lock_out;
        }
        self.advanced = 0.0;
    }

    /// The round is over: what was under way ends with it.
    fn end_round(&mut self) {
        if !self.in_a_round {
            return;
        }
        self.in_a_round = false;
        self.end_free_stretch();
        self.end_lock_out();
        self.was_free = false;
        self.was_attacking = false;
    }

    /// What the opportunities seen come to, with what is under way counted as over.
    fn closed(&self) -> FairPlay {
        let mut report = self.report;
        if self.in_a_round {
            report.longest_lock_out = report.longest_lock_out.max(self.since_opportunity);
            if self.since_opportunity > LONG_LOCK_OUT {
                report.locked_out_ticks += self.since_opportunity;
            }
            if self.free_stretch >= SUSTAINED_TICKS {
                report.sustained_free_ticks += self.free_stretch;
            }
        }
        report
    }
}
