//! [`MoveMeasurements`]: what a character was seen to do when its moves were tried, once, away
//! from any fight a person watches.
//!
//! A catalog says what a character's files say. Files leave much unsaid: an attack built from
//! a helper has no reach in them, and a number written in a state isn't always the number a
//! hit takes. A rehearsal runs the character against a copy of itself, enters its moves with
//! real buttons and writes down here what happened, all in whole numbers in the units a fight
//! runs in, so that it hashes the same on every host. [`MoveCatalog::take_measurements`]
//! then puts what was measured in the place of what the files said.
//!
//! Everything is counted from where the player stood, facing right, as it started: forward is
//! positive and up is negative.
//!
//! [`MoveCatalog::take_measurements`]: crate::MoveCatalog::take_measurements

use std::hash::{Hash, Hasher};

use mugen_commands::RecipeFrame;

use crate::stable_hasher::StableHasher;
use crate::{Extent, MoveMode, ShotPath};

/// One jump, as measured.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct JumpArc {
    /// Ticks from asking for it until its player is in the air.
    pub take_off_ticks: i32,
    /// Ticks from leaving the ground until it is highest.
    pub rise_ticks: i32,
    /// Ticks in the air.
    pub air_ticks: i32,
    /// How high its player's feet get, in game units.
    pub peak_height: i32,
    /// How far forward it carries its player, in game units. Back is negative.
    pub travel: i32,
}

impl JumpArc {
    /// Ticks from asking for it until its player is on the way down.
    pub const fn ticks_to_peak(&self) -> i32 {
        self.take_off_ticks + self.rise_ticks
    }

    /// How far forward it has carried its player by the time it is highest.
    pub const fn travel_by_peak(&self) -> i32 {
        if self.air_ticks > 0 {
            self.travel * self.rise_ticks / self.air_ticks
        } else {
            0
        }
    }
}

/// How a character gets about, as measured. What wasn't measured is `None`, and whoever reads
/// it goes by what it assumed before.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Mobility {
    /// How far it walks each tick, forward and back, in sixteenths of a game unit. Back is
    /// negative.
    pub walk_forward: Option<i32>,
    pub walk_back: Option<i32>,
    /// Ticks from holding down until it is crouching and free to act.
    pub crouch_ticks: Option<i32>,
    pub jump_up: Option<JumpArc>,
    pub jump_forward: Option<JumpArc>,
    pub jump_back: Option<JumpArc>,
    /// A second jump made at the top of one straight up, for a character that has one: counted
    /// from asking for it until it lands.
    pub air_jump: Option<JumpArc>,
}

/// What a move that hits nothing by itself did to where its player is: a dash, a hop back, a
/// roll, a teleport.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MoveMovement {
    /// The move's place in the catalog.
    pub move_index: u16,
    /// Ticks from entering its state until it is over. For one that goes on for as long as its
    /// buttons are held, as a run does, until a moment after they were let go. `None` when it
    /// wasn't over within the ticks a move is given.
    pub ticks: Option<i32>,
    /// How far forward it carried its player, in game units. Back is negative.
    pub travel: i32,
    /// Ticks it had its player off the ground. 0 for one that stays on it.
    pub air_ticks: i32,
    /// Something of its player's side could hit while it ran, which its files didn't tell.
    pub shows_attack: bool,
    /// It wasn't over within the ticks a move is given, and as they ran out its player had no
    /// control and was below the floor, still going down: files that never stop its fall,
    /// which leave their player out of the fight. A move that flies, or that keeps its player
    /// still in a state of its own, is never this.
    #[cfg_attr(feature = "serde", serde(default))]
    pub falls_through_the_floor: bool,
}

impl Hash for MoveMovement {
    /// Every field in the order it is kept, the fall through the floor only where there is
    /// one: what was measured of a move that doesn't fall through hashes as it did before
    /// falls were kept.
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.move_index.hash(state);
        self.ticks.hash(state);
        self.travel.hash(state);
        self.air_ticks.hash(state);
        self.shows_attack.hash(state);
        if self.falls_through_the_floor {
            self.falls_through_the_floor.hash(state);
        }
    }
}

/// When and where one kind of thing an attack hits with was there.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct HostileSpan {
    /// The first tick it was there, counted from entering the move's state, and the last.
    pub first_tick: i32,
    pub last_tick: i32,
    /// Around it on its first tick, and around everywhere it was.
    pub reach_at_first: Extent,
    pub reach_farthest: Extent,
}

impl HostileSpan {
    /// Ticks from its first to its last, both counted.
    pub const fn ticks(&self) -> i32 {
        self.last_tick - self.first_tick + 1
    }
}

/// What an attacking state did when a move that leads to it was entered.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AttackMeasurement {
    /// The state the move's buttons led to.
    pub state: i32,
    /// The attack boxes its player showed while its attack could hit.
    pub body: Option<HostileSpan>,
    /// What it sent out: the attack boxes of its helpers that could hit, and of its projectiles
    /// in flight.
    pub sent: Option<HostileSpan>,
    /// How fast the front of what it sent out went forward over its first ticks, in sixteenths
    /// of a game unit a tick.
    pub sent_speed: i32,
    /// The tick, from entering the state, on which its player was free again. `None` when it
    /// wasn't within the ticks a move is given.
    pub control_back: Option<i32>,
    /// Where its player was then, from where it started: forward, and up from the floor.
    pub ends_forward: i32,
    pub ends_height: i32,
    /// Ticks, of those until it was free again, on which its player showed nothing that can be
    /// hit.
    pub unhittable_ticks: i32,
    /// The power it took.
    pub power_spent: i32,
    /// What it took from someone standing idle within its reach, in life points. `None` when
    /// it touched nobody.
    pub damage: Option<i32>,
    /// Whether a guard stopped it, standing and crouching. `None` for what wasn't tried, as
    /// when the files say, or didn't touch.
    pub guarded_standing: Option<bool>,
    pub guarded_crouching: Option<bool>,
}

impl AttackMeasurement {
    /// A state entered, of which nothing else was seen yet.
    pub const fn entered(state: i32) -> Self {
        Self {
            state,
            body: None,
            sent: None,
            sent_speed: 0,
            control_back: None,
            ends_forward: 0,
            ends_height: 0,
            unhittable_ticks: 0,
            power_spent: 0,
            damage: None,
            guarded_standing: None,
            guarded_crouching: None,
        }
    }

    /// The first tick anything of it could hit.
    pub fn first_hostile_tick(&self) -> Option<i32> {
        let spans = self.body.iter().chain(&self.sent);
        spans.map(|span| span.first_tick).min()
    }

    /// The last tick anything of it could hit.
    pub fn last_hostile_tick(&self) -> Option<i32> {
        let spans = self.body.iter().chain(&self.sent);
        spans.map(|span| span.last_tick).max()
    }
}

/// What became of one move of the catalog in a rehearsal.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum RehearsedMove {
    /// It wasn't got to: the allowance ran out first, or nothing was rehearsed.
    #[default]
    NotReached,
    /// It is only made after another move, which a rehearsal doesn't set up.
    FollowsAnother,
    /// It leads to a state that was measured through another move.
    SharesAState,
    /// Its buttons were pressed and its state wasn't entered.
    DidNotComeOut,
    /// Its state was entered.
    CameOut,
}

/// What a rehearsal spent, and how far it got.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RehearsalCounters {
    /// Ticks of its own fight that were run.
    pub ticks: u32,
    /// Those, each counted once for every player and helper it had: what the allowance is in.
    pub player_ticks: u32,
    /// The most players and helpers its fight had on one tick.
    pub most_players: u32,
    /// Whether everything it set out to measure was got to before the allowance ran out.
    pub finished: bool,
    /// Those of `player_ticks` spent on the moves that hit nothing and on the modes they
    /// lead to, which have an allowance of their own.
    pub mode_player_ticks: u32,
    /// How many moves left the character looking as if in a mode, and were looked into.
    pub mode_candidates: u32,
}

/// Where one of the catalog's unreached entries may have made a move found by pressing buttons.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ProbedFrom {
    /// The entry's place among the catalog's unreached ones.
    pub entry: u16,
    /// A bit for each of its ways, by their places, that held as the buttons started, and
    /// that held on the tick its state was entered: those its player makes it by standing free.
    pub held_at_the_start: u32,
    pub held_when_entered: u32,
}

/// A move found by pressing buttons ([`MoveCatalog::add_probed`]): buttons that made a state
/// no buttons could be read to make, from both sides, where neither nothing held, nor its
/// buttons alone, nor its last frame alone, nor its directions alone made it.
///
/// [`MoveCatalog::add_probed`]: crate::MoveCatalog::add_probed
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ProbedMove {
    /// The state its buttons made.
    pub state: i32,
    /// What was held, as fast as it was pressed: no faster pace is claimed.
    pub frames: Vec<RecipeFrame>,
    /// Every unreached entry to its state with a way that held when it was entered: which of
    /// them it was isn't told when there is more than one.
    pub entries: Vec<ProbedFrom>,
    /// The commands its buttons leave true as the last of them go in, by their numbers, in
    /// order.
    pub commands_made: Vec<u16>,
}

/// What became of one of the catalog's unreached entries when buttons were pressed for it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ProbedEntry {
    /// The allowance ran out before every press that might make it was pressed.
    #[default]
    NotGotTo,
    /// Everything was pressed, and its state was never entered.
    PressedNotEntered,
    /// Its state was entered where none of its ways held.
    EnteredWhereNoWayHeld,
    /// Its state was entered, and so it was by a press that leaves something out: nothing
    /// held, the buttons alone, the last frame alone or the directions alone. Which of them
    /// makes it can't be told.
    EnteredByAControl,
    /// Its state was entered from one side only.
    OneSideOnly,
    /// Its state was entered from both sides, and not after walking or after crouching.
    FailsAfterWalkingOrCrouching,
    /// Its state was entered, and the allowance ran out before it was checked.
    Unverified,
    /// A move was found that may be it.
    Found,
}

/// What pressing buttons for a character's unreached entries came to, and what it spent.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ProbeReport {
    /// How many sets of buttons it set out to press, and how many of them it pressed.
    pub runs: u16,
    pub runs_pressed: u16,
    /// Every press it made: those of the list, those that leave something out, those from the
    /// other side and those after walking and crouching.
    pub presses: u32,
    /// Ticks of its fight, and those each counted once for every player and helper in it.
    pub ticks: u32,
    pub player_ticks: u32,
    /// What became of each unreached entry, by its place.
    pub entries: Vec<ProbedEntry>,
}

/// Everything a rehearsal measured of a character.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MoveMeasurements {
    pub mobility: Mobility,
    /// The moves that only move, in the order of their places in the catalog.
    pub movements: Vec<MoveMovement>,
    /// The attacking states that were entered, in order of their numbers.
    pub attacks: Vec<AttackMeasurement>,
    /// What became of each move of the catalog, by its place. Empty when nothing was rehearsed.
    pub moves: Vec<RehearsedMove>,
    /// The life the measured hits were taken from: all a player of the character has. 0 when
    /// nothing was rehearsed.
    pub life_maximum: i32,
    /// The lasting conditions its moves were seen to leave it in, in the order they were
    /// found: at most [`MOST_MODES`](crate::MOST_MODES).
    pub modes: Vec<MoveMode>,
    /// The state it stood in when both stood ready: where the plain condition rests.
    pub rest_state: i32,
    pub counters: RehearsalCounters,
    /// Where what its fired attacks sent out went, in order of their attacking states' numbers:
    /// one for each that sent something out.
    pub paths: Vec<ShotPath>,
    /// A bit for each move, by its place: what its press was read to come out as, known for
    /// sure, was contradicted by what came out where it was rehearsed. What it comes out as
    /// is then never told ([`MoveCatalog::press_makes`](crate::MoveCatalog::press_makes)).
    /// Empty when nothing was.
    pub contradicted_presses: Vec<u64>,
    /// The moves found by pressing buttons, in the order they were found, and what pressing
    /// them came to. `None` for a character no buttons were pressed for.
    pub probed: Vec<ProbedMove>,
    pub probe: Option<ProbeReport>,
    /// The finishing windows its commands propose, as measured after the rest: nothing for a
    /// character whose commands propose none.
    #[cfg_attr(feature = "serde", serde(default))]
    pub finishing_windows: crate::FinishingWindows,
}

impl Hash for MoveMeasurements {
    /// Everything, in the order it is kept. Paths only where there are any, so that what was
    /// measured of a character whose moves send nothing out hashes as it did before paths were
    /// kept.
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.mobility.hash(state);
        self.movements.hash(state);
        self.attacks.hash(state);
        self.moves.hash(state);
        self.life_maximum.hash(state);
        self.modes.hash(state);
        self.rest_state.hash(state);
        self.counters.hash(state);
        if !self.paths.is_empty() {
            self.paths.hash(state);
        }
        // The same for presses no rehearsal contradicted.
        if !self.contradicted_presses.is_empty() {
            self.contradicted_presses.hash(state);
        }
        // And for a character no buttons were pressed for.
        if let Some(probe) = &self.probe {
            self.probed.hash(state);
            probe.hash(state);
        }
        // And for a character whose commands propose no finishing window, or none measured.
        if !self.finishing_windows.is_empty() {
            self.finishing_windows.hash(state);
        }
    }
}

impl MoveMeasurements {
    /// Whether a rehearsal made these. Those a catalog starts with weren't.
    pub fn were_made(&self) -> bool {
        !self.moves.is_empty() || self.counters.ticks > 0
    }

    /// What all of it hashes to: the same for the same measurements on every host.
    pub fn digest(&self) -> u64 {
        let mut hasher = StableHasher::default();
        self.hash(&mut hasher);
        hasher.finish()
    }

    /// What was measured of the attacking state `number`.
    pub fn attack_in_state(&self, number: i32) -> Option<&AttackMeasurement> {
        let index = self.attacks.binary_search_by_key(&number, |attack| attack.state).ok()?;
        Some(&self.attacks[index])
    }

    /// Whether what the press of the move at `index` was read to come out as was contradicted
    /// where it was rehearsed.
    pub fn press_was_contradicted(&self, index: u16) -> bool {
        let word = self.contradicted_presses.get(index as usize / u64::BITS as usize);
        word.is_some_and(|word| word >> (index as u32 % u64::BITS) & 1 == 1)
    }

    /// Takes note that the press of the move at `index` was contradicted where it was
    /// rehearsed.
    pub fn contradict_press(&mut self, index: u16) {
        let place = index as usize / u64::BITS as usize;
        if self.contradicted_presses.len() <= place {
            self.contradicted_presses.resize(place + 1, 0);
        }
        self.contradicted_presses[place] |= 1 << (index as u32 % u64::BITS);
    }

    /// Where what the attacking state `number` sent out went, and the path's place among
    /// [`paths`](Self::paths).
    pub fn path_in_state(&self, number: i32) -> Option<(u16, &ShotPath)> {
        let place = self.paths.binary_search_by_key(&number, |path| path.state).ok()?;
        Some((place as u16, &self.paths[place]))
    }

    /// What was measured of the move at `index` of the catalog, when it only moves.
    pub fn movement_of(&self, index: u16) -> Option<&MoveMovement> {
        let place = self
            .movements
            .binary_search_by_key(&index, |movement| movement.move_index)
            .ok()?;
        Some(&self.movements[place])
    }

    /// What became of the move at `index` of the catalog.
    pub fn outcome_of(&self, index: u16) -> RehearsedMove {
        self.moves.get(index as usize).copied().unwrap_or_default()
    }

    /// The moves that never give their player back, by their places in the catalog: each came
    /// out where it was rehearsed, only moves, wasn't over within the ticks it was given and
    /// left its player falling through the floor with no control
    /// ([`MoveMovement::falls_through_the_floor`]), and enters no mode but one its player rests
    /// in under the floor with no control ([`MoveMode::rests_under_the_floor`]), which a
    /// survey of the mode can take for one where its player sinks by itself. What wasn't
    /// measured, didn't come out, or is only made after another move is none of them; nor is a
    /// run, which is over once its buttons are let go, nor an attack, nor a flight.
    pub fn lost_moves(&self) -> impl Iterator<Item = u16> + '_ {
        let enters_a_mode = |index: u16| {
            self.modes
                .iter()
                .any(|mode| mode.entered_by == index && !mode.rests_under_the_floor())
        };
        self.movements
            .iter()
            .filter(|movement| movement.falls_through_the_floor && movement.ticks.is_none())
            .map(|movement| movement.move_index)
            .filter(|index| self.outcome_of(*index) == RehearsedMove::CameOut)
            .filter(move |index| !enters_a_mode(*index))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ModeEnding, ModeSign, Steering};

    /// A hop back, the move at `index`, whose rehearsal came out and was over after `ticks`.
    fn hop_back(index: u16, ticks: Option<i32>, falls_through_the_floor: bool) -> MoveMovement {
        MoveMovement {
            move_index: index,
            ticks,
            travel: -60,
            air_ticks: 20,
            shows_attack: false,
            falls_through_the_floor,
        }
    }

    /// A mode in `state` that the move at `index` enters, its player resting `height` above
    /// the floor in it with no control, and nothing else of it.
    fn mode_entered_by(index: u16, state: i32, height: i32) -> MoveMode {
        MoveMode {
            entered_by: index,
            sign: ModeSign::of_state(state),
            enter_ticks: 0,
            power_spent: 0,
            control: false,
            airborne: height > 0,
            height,
            rise: 0,
            steering: Steering::default(),
            walk_forward: None,
            moves: Vec::new(),
            left_by: None,
            leave_ticks: 0,
            damage_scale: None,
            attack_scale: 0,
            defence_scale: 0,
            ending: ModeEnding::Outlasts { ticks: 0 },
            power_drain: 0,
        }
    }

    #[test]
    fn only_a_move_seen_falling_through_the_floor_into_no_mode_but_under_it_is_lost() {
        const ENDS: u16 = 0;
        const FALLS: u16 = 1;
        const NOT_OVER: u16 = 2;
        const ENTERS_A_MODE: u16 = 3;
        const NOT_TRIED_AGAIN: u16 = 4;
        const SINKS_IN_A_MODE: u16 = 5;
        const MODE_HEIGHT: i32 = 40;
        let measurements = MoveMeasurements {
            movements: vec![
                hop_back(ENDS, Some(20), false),
                hop_back(FALLS, None, true),
                hop_back(NOT_OVER, None, false),
                hop_back(ENTERS_A_MODE, None, true),
                hop_back(NOT_TRIED_AGAIN, None, true),
                hop_back(SINKS_IN_A_MODE, None, true),
            ],
            moves: vec![
                RehearsedMove::CameOut,
                RehearsedMove::CameOut,
                RehearsedMove::CameOut,
                RehearsedMove::CameOut,
                RehearsedMove::FollowsAnother,
                RehearsedMove::CameOut,
            ],
            modes: vec![
                mode_entered_by(ENTERS_A_MODE, 700, MODE_HEIGHT),
                mode_entered_by(SINKS_IN_A_MODE, 710, -MODE_HEIGHT),
            ],
            ..MoveMeasurements::default()
        };
        let lost: Vec<u16> = measurements.lost_moves().collect();
        assert_eq!(lost, [FALLS, SINKS_IN_A_MODE]);
        assert_eq!(MoveMeasurements::default().lost_moves().count(), 0, "nothing measured");
    }

    #[test]
    fn a_movement_that_doesnt_fall_through_the_floor_hashes_as_its_other_fields_do() {
        let digest = |hash: &dyn Fn(&mut StableHasher)| {
            let mut hasher = StableHasher::default();
            hash(&mut hasher);
            hasher.finish()
        };
        let movement = hop_back(7, Some(20), false);
        let fields = digest(&|hasher| {
            movement.move_index.hash(hasher);
            movement.ticks.hash(hasher);
            movement.travel.hash(hasher);
            movement.air_ticks.hash(hasher);
            movement.shows_attack.hash(hasher);
        });
        assert_eq!(digest(&|hasher| movement.hash(hasher)), fields);
        let falls = hop_back(7, Some(20), true);
        assert_ne!(digest(&|hasher| falls.hash(hasher)), fields);
    }
}
