//! [`MoveProbe`]: one move of the catalog entered once, and what was seen of it.
//!
//! The move's buttons go in as a person's ([`MoveEntry`]), and from the tick its state is
//! entered the probe writes down what the player's side can hit with and where, when the
//! player is free again and where that leaves it, and what the other player took; and, for a
//! move that isn't over by the end, whether its player is falling through the floor.
//!
//! Its ticks are counted as the other player lives them: from 0 on the tick the move's state
//! first runs, which is what `Time` answers there, and not at all while a pause holds the
//! fight, as a super's does. What it comes to is how long someone has to answer.

use mugen_characters::{AttackMeasurement, Extent, HostileSpan, ModeSign, MoveCatalog, Stance};
use mugen_expressions::{cell, MoveType, StateType};
use mugen_input::{ButtonSet, PlayerButton};

use super::hostile_boxes::{hostile_boxes, shows_a_body, Standpoint};
use super::path_follower::PathFollower;
use mugen_fight::{FightData, FightState, PERSON_COUNT};

use crate::MoveEntry;

/// The root player whose moves are rehearsed, and the copy of it they are tried on.
pub(crate) const SUBJECT: usize = 0;
pub(crate) const DUMMY: usize = 1;

/// How many ticks after something sent out is first seen its front is looked at again, to
/// tell how fast it goes.
const SENT_SPEED_TICKS: i32 = 8;
/// What a speed is kept in: sixteenths of a game unit a tick, as a catalog keeps a
/// projectile's.
const SPEED_FRACTION: i32 = 16;
/// A player more than this many game units below where it stood is below it, and below the
/// floor for one that stood on it: past what rounding leaves of one standing there.
const BELOW_THE_FLOOR: f64 = 1.0;

/// What the other player does while a move is tried on it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DummyHolds {
    Nothing,
    GuardStanding,
    GuardCrouching,
}

impl DummyHolds {
    /// The buttons of it, with back as the player holding them faces.
    fn buttons(self) -> ButtonSet {
        let back = ButtonSet::EMPTY.with(PlayerButton::Left);
        match self {
            Self::Nothing => ButtonSet::EMPTY,
            Self::GuardStanding => back,
            Self::GuardCrouching => back.with(PlayerButton::Down),
        }
    }
}

/// What a probe looks for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ProbeKind {
    /// An attack: it goes on until nothing of it can hit any more and nobody is being hit.
    Attack,
    /// A move that only moves: it is over once its player has left its state and is free.
    Movement,
}

/// How a probe ended.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct ProbeEnd {
    pub came_out: bool,
    pub measurement: AttackMeasurement,
    /// How far forward of where it started the player was when it was free, or when the probe
    /// ended without that.
    pub forward: i32,
    /// Ticks the player was off the ground, of those until it was free.
    pub air_ticks: i32,
    /// Something of the player's side could hit at some point.
    pub showed_attack: bool,
    /// The move came out and wasn't over when the probe ended, and its player then had no
    /// control and was below where it stood, lower than on the tick before: falling through
    /// the floor, for a move tried standing on it.
    pub falls_through_the_floor: bool,
    /// Whether what touched the other player was guarded, every time. `None` when nothing
    /// touched it.
    pub guarded: Option<bool>,
    /// The move's own tick when the probe ended. 0 for one that didn't come out.
    pub move_ticks: i32,
    /// How high above where it started the player's feet were before the tick the move came
    /// out on, in game units.
    pub entered_height: i32,
    /// Where each thing the move sent out went.
    pub path: PathFollower,
}

/// One move being tried.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct MoveProbe {
    index: u16,
    state: i32,
    kind: ProbeKind,
    dummy_holds: DummyHolds,
    entry: MoveEntry,
    /// Whether the entry still has buttons to give.
    entering: bool,
    /// Whether down stays held once the move's buttons are in, as someone who crouched to make
    /// it goes on crouching.
    stays_down: bool,
    ticks: i32,
    most_ticks: i32,
    from: Standpoint,
    /// The state the player was in before the one it started the probe in.
    previous_at_start: i32,
    power_at_start: i32,
    least_power: i32,
    dummy_life_at_start: i32,
    /// The move's own tick, once its state was entered, and how high the player was then.
    move_time: Option<i32>,
    entered_height: i32,
    /// How high above where it stood the player was on the last tick of the move seen, and
    /// whether it was below the floor then and lower than on the tick before.
    height: f64,
    sinking: bool,
    measurement: AttackMeasurement,
    air_ticks: i32,
    touched: bool,
    hit_unguarded: bool,
    /// The mode the move is made from, when it is made from one: back in it, its player is
    /// free as that mode leaves it, which may be with no control.
    mode: Option<ModeSign>,
    path: PathFollower,
}

impl MoveProbe {
    /// Starts on the move at `index` of `catalog`, in `sandbox` as it is now, for `most_ticks`
    /// at most.
    pub fn start(
        sandbox: &FightState,
        catalog: &MoveCatalog,
        index: u16,
        kind: ProbeKind,
        dummy_holds: DummyHolds,
        most_ticks: i32,
    ) -> Self {
        let me = &sandbox.players[SUBJECT];
        let profile = &catalog.moves()[index as usize];
        let state = profile.state;
        let attack_state = catalog.attack_of(profile).map_or(state, |attack| attack.state);
        let mut entry = MoveEntry::default();
        entry.start(index);
        Self {
            index,
            state,
            kind,
            dummy_holds,
            entry,
            entering: true,
            stays_down: profile.stance == Stance::Crouching,
            ticks: 0,
            most_ticks,
            from: Standpoint::of(me),
            previous_at_start: me.cells[cell::PREVIOUS_STATE_NUMBER],
            power_at_start: me.power(),
            least_power: me.power(),
            dummy_life_at_start: sandbox.players[DUMMY].life(),
            move_time: None,
            entered_height: 0,
            height: 0.0,
            sinking: false,
            measurement: AttackMeasurement::entered(state),
            air_ticks: 0,
            touched: false,
            hit_unguarded: false,
            mode: None,
            path: PathFollower::new(attack_state),
        }
    }

    /// Starts on the move at `index` of `catalog` as made from the mode `sign` tells, which
    /// the player in `sandbox` is in: its buttons go in from where the player is.
    pub fn start_in_mode(
        sandbox: &FightState,
        catalog: &MoveCatalog,
        index: u16,
        kind: ProbeKind,
        sign: ModeSign,
        most_ticks: i32,
    ) -> Self {
        let mut probe = Self::start(sandbox, catalog, index, kind, DummyHolds::Nothing, most_ticks);
        probe.entry.start_in_mode(index, sign);
        probe.stays_down = false;
        probe.mode = Some(sign);
        probe
    }

    pub fn index(&self) -> u16 {
        self.index
    }

    /// What each person holds on the next tick.
    pub fn held(&mut self, sandbox: &FightState, catalog: &MoveCatalog) -> [ButtonSet; PERSON_COUNT] {
        let me = &sandbox.players[SUBJECT];
        let mut mine = match self.entering.then(|| self.entry.step(me, catalog)).flatten() {
            Some(held) => held,
            None => {
                self.entering = false;
                ButtonSet::EMPTY
            }
        };
        if self.stays_down && self.entry.has_pressed() {
            mine = mine.with(PlayerButton::Down);
        }
        // Whoever guards holds back once the move is under way, as someone who sees it start:
        // held from before that, back is a walk out of its reach.
        let dummy = &sandbox.players[DUMMY];
        let theirs = match self.move_time {
            Some(_) => self.dummy_holds.buttons().relative_to_facing(dummy.facing.is_left()),
            None => ButtonSet::EMPTY,
        };
        [mine, theirs]
    }

    /// Takes in the tick that has just run. Says how the probe ended, once it has.
    pub fn observe(&mut self, sandbox: &FightState, data: &FightData) -> Option<ProbeEnd> {
        self.ticks += 1;
        // A tick a pause held is none the other player lived.
        let lived = sandbox.pauses.kind_in_force().is_none();
        if let Some(move_time) = &mut self.move_time {
            *move_time += lived as i32;
        } else {
            let me = &sandbox.players[SUBJECT];
            let in_own_states = me.state_owner == me.character;
            let in_the_state = me.state_number() == self.state;
            // A move that touches at once, as a throw does, is already in the state that
            // follows the one its buttons led to.
            let through_it =
                me.cells[cell::PREVIOUS_STATE_NUMBER] == self.state && self.previous_at_start != self.state;
            if !(self.entry.has_pressed() && in_own_states && (in_the_state || through_it)) {
                // Where it is before the tick its move comes out on is where the move starts.
                self.entered_height = self.from.height_to(me.position.y) as i32;
                let gave_up = !self.entering || self.ticks >= self.most_ticks;
                return gave_up.then(|| self.end(sandbox, false));
            }
            // Seen in the state after its first tick, its time is 1 already.
            self.move_time = Some(if in_the_state { me.time() - 1 } else { 0 });
        }
        self.observe_the_move(sandbox, data, lived)
    }

    /// A tick of the move itself, its state once entered. `lived` is whether no pause held it.
    fn observe_the_move(&mut self, sandbox: &FightState, data: &FightData, lived: bool) -> Option<ProbeEnd> {
        let move_time = self.move_time?;
        let me = &sandbox.players[SUBJECT];
        let dummy = &sandbox.players[DUMMY];
        let boxes = hostile_boxes(sandbox, data, SUBJECT, self.from);
        self.path.follow(sandbox, data, move_time);
        if let Some(extent) = boxes.body {
            see(&mut self.measurement.body, move_time, extent);
        }
        if let Some(extent) = boxes.sent {
            see(&mut self.measurement.sent, move_time, extent);
            let first = self.measurement.sent.unwrap_or_else(|| unreachable!("just seen"));
            if move_time == first.first_tick + SENT_SPEED_TICKS {
                let gone = extent.front - first.reach_at_first.front;
                self.measurement.sent_speed = gone * SPEED_FRACTION / SENT_SPEED_TICKS;
            }
        }
        self.least_power = self.least_power.min(me.power());
        let height = self.from.height_to(me.position.y);
        self.sinking = height < -BELOW_THE_FLOOR && height < self.height;
        self.height = height;
        if dummy.move_type() == MoveType::BeingHit {
            self.touched = true;
            self.hit_unguarded |= !dummy.get_hit.guarded;
        }
        self.touched |= dummy.life() < self.dummy_life_at_start;
        if self.measurement.control_back.is_none() {
            self.measurement.unhittable_ticks += (lived && !shows_a_body(data, me)) as i32;
            self.air_ticks += (lived && me.state_type() == StateType::Air) as i32;
            // An attack is over when its player can act again. Something that only moves can
            // keep its player free throughout, as a run does: it is over when its state is.
            let left_the_state = me.state_number() != self.state;
            let back_in_the_mode = self
                .mode
                .is_some_and(|sign| left_the_state && sign.shows_in_state(me.state_number()));
            let free = back_in_the_mode || me.has_control() && (left_the_state || self.kind == ProbeKind::Attack);
            if free {
                self.measurement.control_back = Some(move_time);
                self.measurement.ends_forward = self.from.forward_to(me.position.x) as i32;
                self.measurement.ends_height = self.from.height_to(me.position.y) as i32;
            }
        }
        let free = self.measurement.control_back.is_some();
        let nothing_left = !boxes.any() && dummy.move_type() != MoveType::BeingHit;
        let over = free && (self.kind == ProbeKind::Movement || nothing_left);
        (over || self.ticks >= self.most_ticks).then(|| self.end(sandbox, true))
    }

    fn end(&self, sandbox: &FightState, came_out: bool) -> ProbeEnd {
        let taken = self.dummy_life_at_start - sandbox.players[DUMMY].life();
        let mut measurement = self.measurement;
        measurement.power_spent = (self.power_at_start - self.least_power).max(0);
        measurement.damage = (taken > 0).then_some(taken);
        let me = &sandbox.players[SUBJECT];
        let forward = match measurement.control_back {
            Some(_) => measurement.ends_forward,
            None => self.from.forward_to(me.position.x) as i32,
        };
        let not_over = came_out && measurement.control_back.is_none();
        ProbeEnd {
            came_out,
            measurement,
            forward,
            air_ticks: self.air_ticks,
            showed_attack: measurement.body.is_some() || measurement.sent.is_some(),
            falls_through_the_floor: not_over && !me.has_control() && self.sinking,
            guarded: self.touched.then_some(!self.hit_unguarded),
            move_ticks: self.move_time.unwrap_or(0),
            entered_height: self.entered_height,
            path: self.path,
        }
    }
}

/// Takes `extent`, seen on `tick`, into `span`.
fn see(span: &mut Option<HostileSpan>, tick: i32, extent: Extent) {
    match span {
        Some(span) => {
            span.last_tick = tick;
            span.reach_farthest = span.reach_farthest.around(extent);
        }
        None => {
            *span = Some(HostileSpan {
                first_tick: tick,
                last_tick: tick,
                reach_at_first: extent,
                reach_farthest: extent,
            });
        }
    }
}
