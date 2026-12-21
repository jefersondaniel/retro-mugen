//! Finishing windows: the states of its own a character's commands ask its opponent to be in,
//! proposed by its files ([`MoveCatalog::window_candidates`]), and what a rehearsal measured of
//! them ([`FinishingWindows`]).
//!
//! The files propose and the fight's own run decides, as for ordinary moves. A candidate is a
//! state that a way of one of the catalog's moves asks the opponent to be in, by itself or in a
//! small range, and that is a state of the character's own: in a rehearsal the opponent is a copy
//! of it. What the rehearsal measured of each, in its room, is kept in the catalog's
//! measurements: a state the opponent was put in and held without control until it died with
//! nobody doing anything is a window, and a way naming it whose state was entered from where
//! its other conditions hold is one of its finishers.

use mugen_states::StateRange;

use crate::{MoveCatalog, MoveWay, Stance};

/// The most candidates a catalog proposes. Each costs the rehearsal a short fight; a character
/// that names more has the first of them measured, those named by themselves first.
pub const MOST_WINDOW_CANDIDATES: usize = 12;
/// The most states a range a way names can hold for each of them to be a candidate. A wider
/// range names states the opponent may be in for other reasons, a juggle or a throw's, and none
/// is proposed from it.
pub const MOST_STATES_OF_A_RANGE: i32 = 8;

/// A state the opponent was measured to be held in until it died, with nobody doing anything.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MeasuredWindow {
    pub state: i32,
    /// Ticks from being put in it until it was seen in another state, held still, or dead.
    pub held_in_it: u16,
    /// Ticks from being put in it until it died.
    pub dies_after: u16,
    /// Where its finishers are among the catalog's, and how many.
    pub first_finisher: u16,
    pub finisher_count: u16,
}

/// A way that names a measured window, whose state was entered when its buttons were pressed
/// with the opponent in the window, and which changed how the window ended; and what followed.
/// A finisher is one after which the opponent died.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MeasuredFinisher {
    /// The move whose buttons were pressed, by its place in the catalog, and the way of it that
    /// names the window, by its place among the move's.
    pub move_index: u16,
    pub way: u16,
    /// What its player was in when the buttons went in.
    pub stance: Stance,
    /// How far apart the two were when the buttons started, in game units, as the way's own
    /// distance condition reads it: between their axes for a way that asks a distance between
    /// axes, between their bodies' fronts otherwise.
    pub pressed_at: i16,
    /// Ticks from its first button until its state was entered.
    pub entered_after: u16,
    /// Ticks from entering its state until the opponent died. `None` when it didn't in the
    /// ticks it was followed for.
    pub opponent_died_after: Option<u16>,
    /// For a way that asks a distance: it was pressed again from its band's far edge, came out,
    /// and didn't kill from there. Its reach is then where it was pressed from, short of what
    /// its command allows; otherwise, its whole band.
    pub falls_short_of_its_band: bool,
}

/// What a rehearsal measured of a character's finishing windows. Nothing, for a character
/// whose commands propose none, which is most.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FinishingWindows {
    /// In order of their states.
    pub windows: Vec<MeasuredWindow>,
    /// Laid out by window, in the order each window's were measured.
    pub finishers: Vec<MeasuredFinisher>,
}

impl FinishingWindows {
    pub fn is_empty(&self) -> bool {
        self.windows.is_empty()
    }

    /// The measured window `state` is, when it is one.
    pub fn window(&self, state: i32) -> Option<&MeasuredWindow> {
        let place = self.windows.binary_search_by_key(&state, |window| window.state).ok()?;
        Some(&self.windows[place])
    }

    /// The finishers of `window`.
    pub fn finishers_of(&self, window: &MeasuredWindow) -> &[MeasuredFinisher] {
        let first = window.first_finisher as usize;
        &self.finishers[first..first + window.finisher_count as usize]
    }

    /// The finisher of the window `state` made by the move at `move_index`, when it is one.
    pub fn finisher(&self, state: i32, move_index: u16) -> Option<&MeasuredFinisher> {
        let window = self.window(state)?;
        self.finishers_of(window)
            .iter()
            .find(|finisher| finisher.move_index == move_index)
    }
}

/// A way of one of a catalog's moves that asks the opponent to be in some state.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct NamingWay<'a> {
    pub move_index: u16,
    /// Its place among the move's ways.
    pub way: u16,
    pub conditions: &'a MoveWay,
}

impl MoveCatalog {
    /// The states its commands propose as finishing windows, in order: see the module's notes.
    pub fn window_candidates(&self) -> &[i32] {
        &self.window_candidates
    }

    /// What its rehearsal measured of its finishing windows.
    pub fn finishing_windows(&self) -> &FinishingWindows {
        &self.measurements.finishing_windows
    }

    /// Every way of its moves that asks the opponent to be in state `number`, in the order of the
    /// moves.
    pub fn ways_naming(&self, number: i32) -> impl Iterator<Item = NamingWay<'_>> {
        (self.moves.iter().enumerate()).flat_map(move |(index, profile)| {
            (self.ways_of(profile).iter().enumerate())
                .filter(move |(_, way)| self.names_the_opponents_state(way, number))
                .map(move |(place, way)| NamingWay {
                    move_index: index as u16,
                    way: place as u16,
                    conditions: way,
                })
        })
    }

    /// Whether `way` asks the opponent to be in state `number`, by itself or in a range of at most
    /// [`MOST_STATES_OF_A_RANGE`].
    fn names_the_opponents_state(&self, way: &MoveWay, number: i32) -> bool {
        self.states_way_names(way)
            .any(|(range, _)| range.contains(number) && self.opponent_may_be_in(way, number))
    }

    /// The ranges of states `way` asks the opponent to be in that are narrow enough to propose
    /// windows from, each with whether it is a state named by itself.
    fn states_way_names<'a>(&'a self, way: &MoveWay) -> impl Iterator<Item = (StateRange, bool)> + 'a {
        let opponents = way.condition.and_then(|index| self.way_conditions.get(index as usize));
        let conditions = opponents.map_or(&[][..], |condition| {
            let first = condition.first_opponent as usize;
            &self.opponent_conditions[first..first + condition.opponent_count as usize]
        });
        (conditions.iter().filter(|condition| !condition.contradictory)).flat_map(|condition| {
            let first = condition.first_range as usize;
            let allowed = &self.condition_ranges[first..first + condition.allowed_count as usize];
            (allowed.iter())
                .filter(|range| range.high.saturating_sub(range.low) < MOST_STATES_OF_A_RANGE)
                .map(|range| (*range, range.low == range.high))
        })
    }

    /// Whether what `way` asks of the opponent's state lets it be in `number`.
    fn opponent_may_be_in(&self, way: &MoveWay, number: i32) -> bool {
        let Some(condition) = way.condition.and_then(|index| self.way_conditions.get(index as usize)) else {
            return false;
        };
        let first = condition.first_opponent as usize;
        let conditions = &self.opponent_conditions[first..first + condition.opponent_count as usize];
        conditions.iter().all(|opponent| self.opponent_allows(opponent, number))
    }
}

/// The candidates of `catalog`, whose character has its own states summed up as `own_states`:
/// every state one of its ways asks the opponent to be in that is among them, those named by
/// themselves first under [`MOST_WINDOW_CANDIDATES`], in order.
pub(crate) fn window_candidates_of(catalog: &MoveCatalog, own_states: &mugen_states::MoveAnalysis) -> Vec<i32> {
    let mut found: Vec<(i32, bool)> = Vec::new();
    for profile in catalog.moves() {
        for way in catalog.ways_of(profile) {
            for (range, alone) in catalog.states_way_names(way) {
                for state in range.low..=range.high {
                    let own = own_states.state(state).is_some();
                    if !own || !catalog.opponent_may_be_in(way, state) {
                        continue;
                    }
                    match found.iter_mut().find(|(kept, _)| *kept == state) {
                        Some((_, kept_alone)) => *kept_alone |= alone,
                        None => found.push((state, alone)),
                    }
                }
            }
        }
    }
    found.sort_by_key(|(state, alone)| (!alone, *state));
    found.truncate(MOST_WINDOW_CANDIDATES);
    let mut candidates: Vec<i32> = found.into_iter().map(|(state, _)| state).collect();
    candidates.sort_unstable();
    candidates
}
