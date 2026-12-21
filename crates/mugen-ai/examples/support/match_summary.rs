//! [`MatchSummary`]: what a result run keeps of each computer side of a match beside the result
//! rows, printed on one line a match when `MATCH_SUMMARIES` is set: so that the measures a change is
//! judged by come from runs without the diagnostic lines, which cost far more than the matches.
//!
//! Read from the fight itself, tick by tick, in fought ticks only:
//! - how long it stood idle: holding a guard or waiting, with control, on the ground, with
//!   nothing of the opponent's attacking (its ticks, and the longest such stretch);
//! - how many attacks it began, and what it decided (guards, waits);
//! - its jump cycles: two take-offs in a row (into the air, not being hit, in its own states)
//!   with no attack of its own anywhere between them, and the most of them running;
//! - its touch-free spans: the fought ticks between two of its own contacts (the opponent
//!   losing life, or going into a guard's hit states or into being hit), the longest of them;
//! - its long-still stretches: more than two seconds standing still (moving less than half a
//!   unit a tick, not attacking, not in the air, not being hit);
//! - its slips: the motions its hands got wrong, those taken for a move, those of them whose
//!   buttons went in before its next decision, and those whose move's state was then entered
//!   before that decision: a slip that comes out as what it was weighed as. With `TRACE_SLIPS`
//!   set, each slip taken for a move also prints a `SLIP` line when it is over: what was held as
//!   its buttons went in, the state they went in from and the first state entered after.

use mugen_ai::{Action, ComputerPlayer};
use mugen_characters::MoveCatalog;
use mugen_expressions::{cell, MoveType, StateType};
use mugen_fight::{is_common_guard_state, Player};
use mugen_input::{ButtonSet, PlayerButton};

/// The common states of a guarded hit, as the 1.1 documentation describes them.
const GUARD_HIT_STATES: std::ops::RangeInclusive<i32> = 150..=155;
/// The common states of being hit, as the 1.1 documentation numbers them.
const GET_HIT_STATES: std::ops::RangeInclusive<i32> = 5000..=5099;
/// Standing still: moving less than this a tick, in game units.
const STILL_PER_TICK: f64 = 0.5;
/// A still stretch longer than this many ticks (two seconds) is counted.
const LONG_STILL_TICKS: u32 = 120;
/// What a pad holds that isn't a direction: a press of one of these is a press of buttons.
const DIRECTIONS: [PlayerButton; 4] = [
    PlayerButton::Up,
    PlayerButton::Down,
    PlayerButton::Left,
    PlayerButton::Right,
];

/// What one computer side of one match came to.
#[derive(Clone, Copy, Default, Debug)]
pub struct MatchSummary {
    pub fought_ticks: u32,
    pub idle_ticks: u32,
    pub longest_idle: u32,
    pub attacks_begun: u32,
    pub decisions: u32,
    pub guards: u32,
    pub waits: u32,
    pub takeoffs: u32,
    pub cycles: u32,
    pub longest_cycle_run: u32,
    pub guard_ticks_in_cycles: u32,
    pub touch_free_longest: u32,
    pub own_contacts: u32,
    pub still_stretches: u32,
    pub still_ticks: u32,
    /// Motions its hands got wrong, those taken for a move, those of them whose buttons went in
    /// before its next decision, and those whose move's state was entered after that.
    pub slips: u32,
    pub slips_as_moves: u32,
    pub slips_pressed: u32,
    pub slips_came_out: u32,
    /// Slips taken for waiting through the motion: what one does whose hold its hands leave out.
    pub slips_as_waits: u32,
}

/// A slip taken for a move, until its next decision: the state of that move, and what was held
/// as its buttons went in, with the state they went in from, once they did.
#[derive(Clone, Copy, Debug)]
struct SlipWatched {
    decided_at: u32,
    move_index: u16,
    state: i32,
    pressed: Option<(ButtonSet, i32, u32)>,
    entered_after: Option<i32>,
}

/// Watches one computer side of a match for its [`MatchSummary`].
#[derive(Default)]
pub struct SummaryWatch {
    summary: MatchSummary,
    seen: bool,
    decisions_seen: u32,
    was_attacking: bool,
    was_air: bool,
    last_state: i32,
    last_state_time: i32,
    their_last_life: i32,
    their_last_state: i32,
    idle: u32,
    still: u32,
    last_x: f64,
    takeoff: bool,
    attacked_since: bool,
    guard_ticks: u32,
    run: u32,
    touch_free_from: Option<u32>,
    slip: Option<SlipWatched>,
}

impl SummaryWatch {
    /// One tick of the match is over: `me` is the side's root player, `mine` its character's
    /// moves, `opponent` the other's root player, `computer` its computer player, `held` what its
    /// buttons held on the tick, `fought` whether a round is being fought.
    #[allow(clippy::too_many_arguments)]
    pub fn watch(
        &mut self,
        me: &Player,
        mine: &MoveCatalog,
        opponent: &Player,
        computer: &ComputerPlayer,
        held: ButtonSet,
        tick: u32,
        fought: bool,
    ) {
        let state = me.state_number();
        let state_time = me.time();
        let air = me.state_type() == StateType::Air;
        if !fought || !self.seen {
            self.end_round(tick);
            *self = Self {
                summary: self.summary,
                seen: true,
                decisions_seen: computer.counters.decisions,
                last_state: state,
                last_state_time: state_time,
                their_last_life: opponent.life(),
                their_last_state: opponent.state_number(),
                last_x: me.position.x,
                was_air: air,
                ..Self::default()
            };
            return;
        }
        self.summary.fought_ticks += 1;
        let note = computer.notes().decision;
        let action = note.plan.action;
        if computer.counters.decisions != self.decisions_seen {
            self.decisions_seen = computer.counters.decisions;
            self.end_slip(tick);
            let summary = &mut self.summary;
            summary.decisions += 1;
            match action {
                Action::GuardBack | Action::GuardLow => summary.guards += 1,
                Action::Wait => summary.waits += 1,
                _ => {}
            }
            summary.slips += note.slipped as u32;
            summary.slips_as_waits += (note.slipped && action == Action::Wait) as u32;
            if let (true, Action::Move(index)) = (note.slipped, action) {
                summary.slips_as_moves += 1;
                self.slip = mine.moves().get(index as usize).map(|taken| SlipWatched {
                    decided_at: tick,
                    move_index: index,
                    state: taken.state,
                    pressed: None,
                    entered_after: None,
                });
            }
        }
        self.watch_slip(me, held, state, state_time, tick);
        let summary = &mut self.summary;
        let attacking = me.move_type() == MoveType::Attack;
        let gone_into = state != self.last_state || state_time < self.last_state_time;
        // A new state of one of its catalog's moves, entered while attacking, begins another attack.
        let a_move = mine.moves().iter().any(|known| known.state == state);
        if attacking && (!self.was_attacking || gone_into && a_move) {
            summary.attacks_begun += 1;
        }
        // Idle: guarding or waiting with control on the ground while nothing of his attacks.
        let nothing_coming = opponent.move_type() != MoveType::Attack
            && !opponent.projectiles.iter().any(|projectile| projectile.is_live());
        let idle = me.has_control()
            && !air
            && nothing_coming
            && matches!(action, Action::GuardBack | Action::GuardLow | Action::Wait);
        if idle {
            self.idle += 1;
            summary.idle_ticks += 1;
        } else if self.idle > 0 {
            summary.longest_idle = summary.longest_idle.max(self.idle);
            self.idle = 0;
        }
        // Still: hardly moving, not attacking, on the ground, not being hit.
        let still = !attacking
            && !air
            && me.move_type() != MoveType::BeingHit
            && (me.position.x - self.last_x).abs() < STILL_PER_TICK;
        if still {
            self.still += 1;
        } else {
            self.end_still();
        }
        // Jump cycles: a take-off after a take-off with no attack of its own between them.
        if attacking {
            self.attacked_since = true;
        }
        if is_common_guard_state(state) {
            self.guard_ticks += 1;
        }
        let own_states = me.state_owner == me.character;
        if air && !self.was_air && me.move_type() != MoveType::BeingHit && own_states {
            let summary = &mut self.summary;
            summary.takeoffs += 1;
            if self.takeoff {
                if self.attacked_since {
                    self.run = 0;
                } else {
                    summary.cycles += 1;
                    summary.guard_ticks_in_cycles += self.guard_ticks;
                    self.run += 1;
                    summary.longest_cycle_run = summary.longest_cycle_run.max(self.run);
                }
            }
            self.takeoff = true;
            self.attacked_since = attacking;
            self.guard_ticks = 0;
        }
        // Touch-free spans: between two of its own contacts on him.
        let their_state = opponent.state_number();
        let contact = opponent.life() < self.their_last_life
            || (GUARD_HIT_STATES.contains(&their_state) && !GUARD_HIT_STATES.contains(&self.their_last_state))
            || (GET_HIT_STATES.contains(&their_state) && !GET_HIT_STATES.contains(&self.their_last_state));
        let from = *self.touch_free_from.get_or_insert(tick);
        if contact {
            self.summary.own_contacts += 1;
            self.summary.touch_free_longest = self.summary.touch_free_longest.max(tick - from);
            self.touch_free_from = Some(tick);
        }
        self.was_attacking = attacking;
        self.was_air = air;
        self.last_state = state;
        self.last_state_time = state_time;
        self.their_last_life = opponent.life();
        self.their_last_state = their_state;
        self.last_x = me.position.x;
    }

    /// One tick, `tick`, of the slip under way, if one is: its buttons going in, and the state they
    /// lead to.
    fn watch_slip(&mut self, me: &Player, held: ButtonSet, state: i32, state_time: i32, tick: u32) {
        let Some(slip) = self.slip.as_mut() else {
            return;
        };
        let buttons = held.difference(held.only(&DIRECTIONS));
        if slip.pressed.is_none() && !buttons.is_empty() {
            // The state the press is read from is the one its player was in on the tick before.
            slip.pressed = Some((held, self.last_state, tick));
            self.summary.slips_pressed += 1;
        }
        let entered = state != self.last_state || state_time < self.last_state_time;
        if slip.pressed.is_some() && slip.entered_after.is_none() && entered {
            slip.entered_after = Some(state);
        }
        // A move that touches at once, as a throw does, may have been passed through on the way.
        let passed_through = entered && me.cells[cell::PREVIOUS_STATE_NUMBER] == slip.state;
        let in_it = state == slip.state || passed_through;
        if slip.pressed.is_some() && in_it && me.state_owner == me.character {
            self.summary.slips_came_out += 1;
            let slip = *slip;
            self.slip = None;
            print_slip(&slip, true, tick);
        }
    }

    /// The slip under way is over, by a decision after it or the end of a round: it is printed,
    /// when slips are traced.
    fn end_slip(&mut self, tick: u32) {
        if let Some(slip) = self.slip.take() {
            print_slip(&slip, false, tick);
        }
    }

    /// What the match came to, with what is under way counted as over.
    pub fn summary(&mut self, tick: u32) -> MatchSummary {
        self.end_round(tick);
        self.summary
    }

    fn end_still(&mut self) {
        if self.still > LONG_STILL_TICKS {
            self.summary.still_stretches += 1;
            self.summary.still_ticks += self.still;
        }
        self.still = 0;
    }

    /// A round is over, or the match: the stretches under way end with it.
    fn end_round(&mut self, tick: u32) {
        self.end_slip(tick);
        if self.idle > 0 {
            self.summary.longest_idle = self.summary.longest_idle.max(self.idle);
            self.idle = 0;
        }
        self.end_still();
        if let Some(from) = self.touch_free_from.take() {
            self.summary.touch_free_longest = self.summary.touch_free_longest.max(tick.saturating_sub(from));
        }
        self.takeoff = false;
        self.run = 0;
    }
}

/// Prints the `SLIP` line of `slip`, over at `tick`, when slips are traced: whether it came out,
/// when it was decided, what it was taken for, what was held as its buttons went in and from
/// which state, and the first state entered after.
fn print_slip(slip: &SlipWatched, came_out: bool, tick: u32) {
    if !slips_traced() {
        return;
    }
    let (held, from, pressed_at) = slip.pressed.unwrap_or((ButtonSet::EMPTY, -1, 0));
    eprintln!(
        "SLIP came_out {} decided {} taken_as {} state {} pressed {:011b} at {} from {} entered {} over {}",
        came_out as u8,
        slip.decided_at,
        slip.move_index,
        slip.state,
        held.bits(),
        pressed_at,
        from,
        slip.entered_after.unwrap_or(-1),
        tick,
    );
}

/// Whether each slip taken for a move prints its `SLIP` line (`TRACE_SLIPS`).
fn slips_traced() -> bool {
    std::env::var_os("TRACE_SLIPS").is_some()
}
