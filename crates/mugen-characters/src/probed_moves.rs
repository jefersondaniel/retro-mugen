//! Moves found by pressing buttons: [`MoveCatalog::add_probed`].
//!
//! Some characters read their motions through a helper of their own and keep each step of one
//! as an explod made while the step before is out. Nothing true at once in a command file
//! tells the order of those steps, so the entries that ask for them are left with no buttons:
//! the catalog lays each out as an [`UnreachedMove`], a move with no frames, and a rehearsal
//! presses a short list of buttons, as a person would, to find what makes them. What it found
//! ([`ProbedMove`]) becomes a move of the catalog, after the moves its files give, the same
//! way on the background worker that rehearses and in the game that takes the measurements in.
//!
//! What was found is what was pressed, from where it was pressed: its pace is the one pressed,
//! and none faster is claimed. Which entry made it isn't told by the files: every entry to its
//! state with a way that held when its state was entered may be the one, and the move is made
//! by those ways, standing free, all of them left unproven until a rehearsal sees it come out.
//! Its explods were witnessed, not read: in what a press of it comes out as, its own entries
//! are only ever possible. It follows nothing: no way of it is a way after another move.

use mugen_commands::{CommandNeed, HeldBefore, InputRecipe, LeadIn};
use mugen_expressions::StateType;
use mugen_states::{Changes, ControlAfter, DistanceMeasure, StateRange};

use crate::move_refinement::made_standing_free;
use crate::press_entries::{OnThePress, MINUS_ONE};
use crate::{
    DistanceSpan, FallThroughs, MoveCatalog, MoveProfile, MoveWay, PressEntry, PressSlice, ProbedMove, WaysRead,
    BOUND_ROUNDING,
};

/// How many ticks nothing is held before the buttons of a move found by pressing them: as
/// many as when they were found, and when they were checked after walking and after
/// crouching. A found move's recipe is said to follow anything held after these.
pub const PROBED_QUIET_TICKS: u8 = 2;

/// A change of state of the negative states that no buttons could be read to make, laid out
/// as a move with no frames: its state, role, stance, attack and power, its ways among the
/// catalog's unreached ways.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct UnreachedMove {
    pub profile: MoveProfile,
    /// The negative state its controller is in, and its place among all of the character's.
    pub negative_state: i8,
    pub controller: u32,
    /// What its state takes of power by itself, whatever its ways ask.
    pub(crate) power_of_its_state: i32,
}

/// A controller of the negative states that can change what an entry reads, laid out before
/// any press of it is known: what the press of a found move is laid out from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct PressTemplate {
    pub negative_state: i8,
    pub changes: Changes,
    pub changes_state: bool,
    /// The state a change of state leads to, as written. `None` for any other controller, and
    /// where it is worked out as the fight runs.
    pub destination: Option<i32>,
    pub control_after: ControlAfter,
    pub more_ways_than_kept: bool,
    /// Where its ways are among the catalog's template ways, and how many.
    pub first_way: u32,
    pub way_count: u16,
}

/// One way of a [`PressTemplate`], with the commands it asks for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct TemplateWay {
    /// Its states are among the catalog's template ranges.
    pub way: MoveWay,
    /// Where the commands it wants and doesn't want are among the catalog's template needs.
    pub first_need: u32,
    pub need_count: u16,
    /// It asks its commands of a helper, which hears them as it faces: what it asks of them
    /// isn't read.
    pub heard_through_a_helper: bool,
    /// The move of the files' catalog it is a way of, when there is one.
    pub way_of_move: Option<u16>,
}

/// What a player had on the tick a state was entered, or as a press started.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EnteredFrom {
    pub state_type: StateType,
    pub control: bool,
    pub power: i32,
    pub state: i32,
    /// `Time` in that state.
    pub time: i32,
    /// What `P2BodyDist X` and `P2Dist X` answered, in game units.
    pub between_bodies: DistanceSpan,
    pub between_axes: DistanceSpan,
}

impl MoveCatalog {
    /// The changes of state of the negative states no buttons could be read to make, laid out
    /// as moves with no frames, in the order of the file. None for a character that keeps no
    /// motion as steps in explods.
    pub fn unreached(&self) -> &[UnreachedMove] {
        &self.unreached
    }

    /// The ways of `entry`, one of [`unreached`](Self::unreached).
    pub fn ways_of_unreached(&self, entry: &UnreachedMove) -> &[MoveWay] {
        let first = entry.profile.first_way as usize;
        &self.unreached_ways[first..first + entry.profile.way_count as usize]
    }

    /// A bit for each way of the unreached entry at `index`, by its place, that a player
    /// standing free makes it by and that may hold for a player that has what `from` says:
    /// nothing it reads says otherwise.
    pub fn unreached_ways_held(&self, index: u16, from: &EnteredFrom) -> u32 {
        let Some(entry) = self.unreached.get(index as usize) else {
            return 0;
        };
        let mut held = 0;
        for (place, way) in self.ways_of_unreached(entry).iter().enumerate() {
            let holds = made_standing_free(way, &entry.profile)
                && way.state_types.contains(from.state_type)
                && way.control.is_none_or(|wanted| wanted == from.control)
                && from.power >= way.least_power
                && from.time >= way.least_time
                && !self.unreached_way_refuses(way, from.state)
                && distance_may_hold(way, from);
            held |= (holds as u32) << place;
        }
        held
    }

    /// Whether the move at `index` was found by pressing buttons.
    pub fn is_found_by_pressing(&self, index: u16) -> bool {
        (index as usize) < self.moves.len() && (index as usize) >= self.moves.len() - self.probed_moves as usize
    }

    /// Puts each move of `probed` after the moves of the catalog, in order, with the press
    /// its buttons meet in the negative states. See the module's notes. A rehearsal does it to
    /// a copy of the catalog to rehearse them, and [`take_measurements`](Self::take_measurements)
    /// does it first, so both have each found move in the same place.
    pub fn add_probed(&mut self, probed: &[ProbedMove]) {
        for found in probed {
            let entries = found
                .entries
                .iter()
                .filter(|from| (from.entry as usize) < self.unreached.len());
            let Some(first) = entries.clone().next().map(|from| self.unreached[from.entry as usize]) else {
                continue;
            };
            let first_way = self.ways.len() as u32;
            let mut least_power = None;
            for from in entries {
                let entry = self.unreached[from.entry as usize];
                let first = entry.profile.first_way as usize;
                for place in 0..entry.profile.way_count as usize {
                    if from.held_when_entered >> place & 1 == 0 {
                        continue;
                    }
                    let mut way = self.unreached_ways[first + place];
                    let ranges = way.first_range as usize..(way.first_range as usize + ranges_of(&way));
                    way.first_range = self.ranges.len() as u32;
                    self.ranges.extend_from_slice(&self.unreached_ranges[ranges]);
                    // Its explods were witnessed, not read.
                    way.unproven = true;
                    least_power = Some(least_power.map_or(way.least_power, |least: i32| least.min(way.least_power)));
                    self.ways.push(way);
                }
            }
            let first_frame = self.frames.len() as u32;
            self.frames.extend_from_slice(&found.frames);
            let before_last = found.frames.len().saturating_sub(1);
            let ticks_before: u32 = found.frames[..before_last].iter().map(|frame| frame.ticks as u32).sum();
            let quiet = LeadIn {
                straight_on: false,
                quiet_ticks: PROBED_QUIET_TICKS,
            };
            self.moves.push(MoveProfile {
                first_frame,
                frame_count: found.frames.len() as u16,
                ticks_to_enter: (ticks_before + 1).min(u16::MAX as u32) as u16,
                lead_ins: [quiet; HeldBefore::COUNT],
                // What the command reader says of how long a motion waits for its button is
                // of declared commands, not of what a helper keeps.
                reads_back: 0,
                first_way,
                way_count: (self.ways.len() as u32 - first_way) as u16,
                power_cost: first.power_of_its_state.max(least_power.unwrap_or_default()),
                ..first.profile
            });
            self.probed_moves += 1;
            self.lay_out_found_press(found);
        }
        self.way_columns = crate::WayColumns::of(self);
        self.button_columns = crate::ButtonColumns::of(self);
    }

    /// Lays out what the press of `found`, the last move of the catalog, meets in the negative
    /// states: every controller there its buttons may make pass, in the order they run.
    fn lay_out_found_press(&mut self, found: &ProbedMove) {
        let made = |need: &CommandNeed| found.commands_made.binary_search(&need.name).is_ok() == need.wanted;
        let first_entry = self.press_entries.len() as u32;
        // Whether the press meets each entry laid out through a command of its own: what its
        // commands were as its last buttons went in, and on the tick before.
        let mut true_then = Vec::new();
        for name in found.commands_made.iter().map(|name| *name as usize) {
            true_then.resize(true_then.len().max(name + 1), false);
            true_then[name] = true;
        }
        let before = InputRecipe {
            frames: found.frames[..found.frames.len().saturating_sub(1)].to_vec(),
        };
        let true_before = self.commands.names_true_after(&before);
        let on_the_press = OnThePress {
            true_then: &true_then,
            true_before: &true_before,
        };
        let mut met = Vec::new();
        for template in self.press_templates.clone() {
            let first = template.first_way as usize;
            let ways = &self.template_ways[first..first + template.way_count as usize];
            let kept: Vec<TemplateWay> = (ways.iter())
                .filter(|way| {
                    let needs = &self.template_needs[way.first_need as usize..][..way.need_count as usize];
                    way.heard_through_a_helper || needs.iter().all(made)
                })
                .copied()
                .collect();
            if kept.is_empty() && !template.more_ways_than_kept {
                continue;
            }
            let destination = template
                .destination
                .filter(|state| self.moves.iter().any(|profile| profile.state == *state));
            let way_of_move = kept.first().and_then(|way| way.way_of_move);
            let ways_of_move = way_of_move.filter(|_| kept.iter().all(|way| way.way_of_move == way_of_move));
            met.push(kept.iter().any(|way| {
                let needs = &self.template_needs[way.first_need as usize..][..way.need_count as usize];
                !way.heard_through_a_helper && on_the_press.meets(needs)
            }));
            let first_way = self.entry_ways.len() as u32;
            for TemplateWay { mut way, .. } in kept.iter().copied() {
                let ranges = way.first_range as usize..(way.first_range as usize + ranges_of(&way));
                way.first_range = self.entry_ranges.len() as u32;
                self.entry_ranges.extend_from_slice(&self.template_ranges[ranges]);
                self.entry_ways.push(way);
            }
            self.press_entries.push(PressEntry {
                negative_state: template.negative_state,
                changes: template.changes,
                changes_state: template.changes_state,
                destination,
                leads_elsewhere: template.destination.is_some() && destination.is_none(),
                control_after: template.control_after,
                first_way,
                way_count: kept.len() as u16,
                more_ways_than_kept: template.more_ways_than_kept,
                ways_of_move,
                ways_read: WaysRead::of(&self.entry_ways[first_way as usize..]),
            });
        }
        // Its entries of -3 and -2 come first, as the templates are in the order they run.
        let before_minus_one = (self.press_entries[first_entry as usize..].iter())
            .take_while(|entry| entry.negative_state != MINUS_ONE)
            .count();
        let first_of_minus_one = first_entry + before_minus_one as u32;
        self.presses.push(PressSlice {
            first_entry: first_of_minus_one,
            entry_count: (self.press_entries.len() as u32 - first_of_minus_one) as u16,
            first_before_minus_one: first_entry,
            before_minus_one: before_minus_one as u16,
            made_outside_the_negative_states: false,
        });
        let entries = &self.press_entries[first_of_minus_one as usize..];
        let met = &met[before_minus_one..];
        let own = self.moves.last().map_or(i32::MIN, |profile| profile.state);
        let moves = &self.moves;
        let fall_throughs = FallThroughs::below(entries, met, own, |entry| {
            let destination = entry.destination?;
            (entry.ways_of_move).or_else(|| {
                (moves.iter())
                    .position(|profile| profile.state == destination)
                    .map(|place| place as u16)
            })
        });
        self.fall_throughs.push(fall_throughs);
    }

    /// Whether the unreached way `way` refuses state `number`.
    fn unreached_way_refuses(&self, way: &MoveWay, number: i32) -> bool {
        let first = way.first_range as usize + way.allowed_count as usize;
        let refused: &[StateRange] = &self.unreached_ranges[first..first + way.refused_count as usize];
        refused.iter().any(|range| range.contains(number))
    }
}

/// How many state ranges `way` names, allowed and refused.
fn ranges_of(way: &MoveWay) -> usize {
    way.allowed_count as usize + way.refused_count as usize
}

/// Whether what `way` asks of the opponent's distance may hold for a player that has what
/// `from` says: a distance within rounding of a bound settles nothing.
fn distance_may_hold(way: &MoveWay, from: &EnteredFrom) -> bool {
    let span = match way.distance_measure {
        DistanceMeasure::BetweenBodies => from.between_bodies,
        DistanceMeasure::BetweenAxes => from.between_axes,
    };
    let too_far = way
        .opponent_within
        .is_some_and(|within| span.least > within + BOUND_ROUNDING);
    let too_near = way
        .opponent_beyond
        .is_some_and(|beyond| span.most < beyond - BOUND_ROUNDING);
    !too_far && !too_near
}
