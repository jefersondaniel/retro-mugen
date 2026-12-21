//! How often this opponent meets a landing, learned from the computer's own take-offs.
//!
//! Four cells: the kind of take-off (a plain jump; a jump-in with its air move planned at take-off), by what
//! the deciding sight showed of the opponent (free; reeling, guard-stunned or down). Each keeps a count of
//! opportunities and of landing hits among them, in sixteenths of one, decayed at each new opportunity of its
//! cell by a twelfth rounded up, so that what is left of an old count goes on falling to nothing. Nothing
//! decays without an opportunity: a computer that stops taking off learns nothing more.
//!
//! An opportunity is a take-off the planner predicted to land within reach of some attack the landing's
//! span admits (its exposure, [`crate::planner`]'s `landing_exposure`). It is settled from the computer's own
//! body only: hit (not guarded) on the ticks of its landing that are priced, from touchdown until a crouching
//! guard or acting is first possible, or not; struck before a normal landing, it counts as an opportunity with
//! no landing hit; a round that ends before touchdown settles nothing. It is settled into the record of the
//! enemy it was opened against, whoever the computer weighs meanwhile.
//!
//! A take-off is followed through the decisions made while its jump start runs, and ended unsettled only when
//! its own player is seen on the ground acting otherwise once that began (replaced), or, before it began, by the
//! next decision; one not seen in the air within its character's longest measured jump start and the hold of up
//! is settled as never left ([`take_off_bound`]).
//!
//! The estimate for a candidate whose prior probability is `p0` is `(s·p0 + k) / (s + n)`, `s` =
//! [`PRIOR_STRENGTH`]: with nothing observed it is `p0` itself.
//!
//! Each enemy record keeps its four cells (8 bytes) and the computer player the landing being followed (4
//! bytes, the place of the record it was opened against among them). They are not carried from one fight to
//! the next: a record starts from nothing when its enemy is first shown, as everything but the handed-over
//! habits does. The planner prices take-offs by the counts of the enemy it weighs against while it decides.

use crate::planner::landing_exposure::PROBABILITY_ONE;
use crate::quotient::quotient;

/// How much the prior probability weighs against what was seen, in opportunities.
pub const PRIOR_STRENGTH: i64 = 4;
/// One opportunity, or one hit, in the counts' units: sixteenths, so that a decay of a twelfth can be kept
/// in a byte (the counts settle near twelve opportunities, 181 to 192 units).
pub const ONE_COUNTED: u8 = 16;
/// Each new opportunity of a cell leaves this much less than a whole of what was counted before.
pub const DECAY_DIVISOR: u8 = 12;
/// Four cells: two kinds of take-off by two sights of the opponent.
pub const CELLS: usize = 4;

/// The kind of take-off a cell is of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TakeOff {
    Plain,
    JumpIn,
}

/// The cell of a take-off of `take_off`, the opponent seen `held` (reeling, guard-stunned or down) or free.
pub fn cell_of(take_off: TakeOff, held: bool) -> usize {
    let kind = match take_off {
        TakeOff::Plain => 0,
        TakeOff::JumpIn => 1,
    };
    kind * 2 + held as usize
}

/// The four cells' counts: opportunities and landing hits, in [`ONE_COUNTED`]ths.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct LandingRates {
    opportunities: [u8; CELLS],
    hits: [u8; CELLS],
}

impl LandingRates {
    /// The discounted opportunities and hits of `cell`, in [`ONE_COUNTED`]ths.
    pub fn counts(&self, cell: usize) -> (u8, u8) {
        (self.opportunities[cell], self.hits[cell])
    }

    /// One more opportunity of `cell`, `hit` or not: what was counted falls by a twelfth, rounded up, then
    /// the opportunity is added, and the hit.
    pub fn opportunity(&mut self, cell: usize, hit: bool) {
        let decayed = |count: u8| count - count.div_ceil(DECAY_DIVISOR);
        self.opportunities[cell] = decayed(self.opportunities[cell]) + ONE_COUNTED;
        self.hits[cell] = decayed(self.hits[cell]) + if hit { ONE_COUNTED } else { 0 };
    }

    /// The estimate for a candidate of `cell` whose prior probability is `p0`, both in
    /// [`PROBABILITY_ONE`]ths: `(s·p0 + k) / (s + n)`.
    pub fn estimate(&self, cell: usize, p0: i64) -> i64 {
        let unit = ONE_COUNTED as i64;
        let (n, k) = (self.opportunities[cell] as i64, self.hits[cell] as i64);
        quotient(
            PRIOR_STRENGTH * unit * p0 + k * PROBABILITY_ONE,
            PRIOR_STRENGTH * unit + n,
        )
    }

    /// Folds what it holds into numbers, for telling two computer players apart.
    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(u32::from_le_bytes(self.opportunities));
        fold(u32::from_le_bytes(self.hits));
    }
}

/// What a take-off opened as an opportunity came to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LandingOutcome {
    /// Hit, not guarded, from touchdown until it was seen on the ground with control.
    Hit,
    /// Landed and seen with control, unhit.
    Unhit,
    /// Hit in the air, before a normal landing: an opportunity with no landing hit, counted apart.
    StruckBeforeLanding,
    /// Hit before it left the ground: no take-off, so no opportunity; counted apart.
    NeverLeft,
    /// After its jump start began, its player was seen on the ground acting otherwise (with
    /// control again, attacking or guarding): the take-off was given up or turned into something else. No
    /// opportunity.
    Replaced,
    /// Not seen in the air within the ticks its character's jump start can take: pressed and not
    /// made, it never left the ground. No opportunity.
    NotMade,
}

impl LandingOutcome {
    /// Whether it was a take-off whose landing this opponent could meet: one to count.
    pub fn is_opportunity(self) -> bool {
        matches!(self, Self::Hit | Self::Unhit | Self::StruckBeforeLanding)
    }
}

/// Where an opportunity stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Phase {
    #[default]
    None,
    /// Chosen; not seen off the ground yet.
    Chosen,
    /// Chosen, and its player seen in what a jump start looks like (on the ground, no control,
    /// neither attacking, guarding nor hit); not seen off the ground yet. Decisions made meanwhile don't end it.
    Starting,
    Aloft,
    /// Down, not yet seen with control.
    Landed,
}

/// What its own player shows on a tick, as far as a pending landing goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct OwnLandingTick {
    pub in_the_air: bool,
    /// Being hit, a hit taken and not guarded.
    pub hit: bool,
    pub control: bool,
    /// The round is being fought.
    pub acting: bool,
    /// Attacking, by its move type, or in a guard state.
    pub attacking_or_guarding: bool,
    /// Being hit by its move type, struck on this tick or not.
    pub being_hit: bool,
    /// A pause holds its player on this tick, as the screen shows it: a jump start doesn't run.
    pub held: bool,
}

impl OwnLandingTick {
    /// What a jump start looks like: on the ground, no control, not attacking, guarding or hit.
    fn in_a_jump_start(&self) -> bool {
        !self.in_the_air && !self.control && !self.hit && !self.attacking_or_guarding && !self.being_hit
    }

    /// On the ground doing something a jump start isn't: with control, attacking or guarding.
    fn acting_otherwise(&self) -> bool {
        !self.in_the_air && (self.control || self.attacking_or_guarding)
    }
}

/// The most ticks after touchdown a landing is followed for.
const MOST_LANDING_TICKS: u8 = 30;
/// A pending landing's cell takes the lowest bits of its byte, as many as the cells need; the place of the
/// enemy record it was opened against goes above them, so that remembering whose landing it was takes no
/// byte more.
const CELL_BITS: u32 = 2;
const CELL_MASK: u8 = (1 << CELL_BITS) - 1;
const _: () = assert!(CELLS <= 1 << CELL_BITS && crate::ENEMIES_SEEN << CELL_BITS <= u8::MAX as usize + 1);

/// The take-off whose landing is being followed: its cell and the place of the enemy record it was opened
/// against (one byte, the cell in its lowest bits), for how many ticks from touchdown its landing is open
/// (until a crouching guard is possible or its player can act, whichever is later), and how many have gone by.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PendingLanding {
    phase: Phase,
    cell_and_record: u8,
    open_for: u8,
    /// From touchdown, the ticks gone by. Before it, the ticks left for the take-off to leave the ground, counted
    /// from its jump start's first tick: 0 when it was opened with no such bound.
    since_touchdown: u8,
}

impl PendingLanding {
    /// A take-off of `cell` chosen against the enemy whose record is at `record`, its landing open `open_for`
    /// ticks from touchdown: an opportunity of that enemy's once settled. With no bound to leave the ground
    /// within, the next decision set about before it is seen to begin its jump start ends it; a decision sets
    /// about a take-off with one ([`chosen_leaving_within`](Self::chosen_leaving_within)).
    pub fn chosen(cell: usize, open_for: i32, record: usize) -> Self {
        Self {
            phase: Phase::Chosen,
            cell_and_record: (record as u8) << CELL_BITS | cell as u8 & CELL_MASK,
            open_for: open_for.clamp(0, MOST_LANDING_TICKS as i32) as u8,
            since_touchdown: 0,
        }
    }

    /// As [`chosen`](Self::chosen), and given `leave_within` ticks to leave the ground: decisions
    /// made while its jump start runs don't end it; its player seen on the ground acting otherwise once its jump
    /// start began does (replaced), and so does staying on the ground that long (never left).
    pub fn chosen_leaving_within(cell: usize, open_for: i32, record: usize, leave_within: i32) -> Self {
        Self {
            since_touchdown: leave_within.clamp(1, u8::MAX as i32) as u8,
            ..Self::chosen(cell, open_for, record)
        }
    }

    pub fn is_pending(&self) -> bool {
        self.phase != Phase::None
    }

    /// Its player was seen in its jump start, and is not yet off the ground.
    pub fn is_starting(&self) -> bool {
        self.phase == Phase::Starting
    }

    pub fn cell(&self) -> usize {
        (self.cell_and_record & CELL_MASK) as usize
    }

    /// The place of the enemy record it was opened against, where what it comes to is counted.
    pub fn record(&self) -> usize {
        (self.cell_and_record >> CELL_BITS) as usize
    }

    /// Folds what it holds into numbers, for telling two computer players apart: where the take-off
    /// stands, whose and which cell it is, how long its landing is open and the ticks gone by.
    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        let phase = match self.phase {
            Phase::None => 0,
            Phase::Chosen => 1,
            Phase::Starting => 2,
            Phase::Aloft => 3,
            Phase::Landed => 4,
        };
        fold(
            phase
                | (self.cell_and_record as u32) << 8
                | (self.open_for as u32) << 16
                | (self.since_touchdown as u32) << 24,
        );
    }

    /// The record at `record` was dropped or given to another enemy: the enemy this landing was opened
    /// against left the fight, and nothing of it is counted for anyone else.
    pub fn record_dropped(&mut self, record: usize) {
        if self.is_pending() && self.record() == record {
            *self = Self::default();
        }
    }

    /// Another decision was set about before its player left the ground: the take-off never was. Only
    /// before its jump start was seen: a decision made while that runs merely follows it. Says whether it ended it.
    pub fn superseded(&mut self) -> bool {
        if self.phase == Phase::Chosen {
            *self = Self::default();
            return true;
        }
        false
    }

    /// One tick of its own player: what the take-off came to, once settled. A round that ends before
    /// touchdown settles nothing.
    pub fn step(&mut self, tick: OwnLandingTick) -> Option<LandingOutcome> {
        if !tick.acting {
            *self = Self::default();
            return None;
        }
        // A take-off opened with a bound to leave the ground within.
        let bounded = matches!(self.phase, Phase::Chosen | Phase::Starting) && self.since_touchdown > 0;
        let outcome = match self.phase {
            Phase::None => return None,
            Phase::Chosen | Phase::Starting if tick.hit => Some(LandingOutcome::NeverLeft),
            Phase::Chosen | Phase::Starting if tick.in_the_air => {
                self.phase = Phase::Aloft;
                self.since_touchdown = 0;
                None
            }
            Phase::Chosen if !bounded => None,
            Phase::Starting if tick.acting_otherwise() => Some(LandingOutcome::Replaced),
            // Before its jump start is seen the next decision ends it: a jump start may begin
            // late, after a freeze or once its player has control back, so the bound counts from its first tick.
            Phase::Chosen if !tick.in_a_jump_start() => None,
            // A tick a pause holds its player on is no tick of its jump start.
            Phase::Starting if tick.held => None,
            Phase::Chosen | Phase::Starting => {
                self.phase = Phase::Starting;
                self.since_touchdown -= 1;
                (self.since_touchdown == 0).then_some(LandingOutcome::NotMade)
            }
            // A hit seen on the tick its player is back on the ground (already in the state the hit put it in) is
            // the landing's: what touches down and is hit on the same tick was swept, not struck in the air.
            Phase::Aloft if tick.hit && tick.in_the_air => Some(LandingOutcome::StruckBeforeLanding),
            Phase::Aloft => {
                if !tick.in_the_air {
                    self.phase = Phase::Landed;
                    // The tick it touches down on is the landing's first.
                    return self.landed(tick);
                }
                None
            }
            Phase::Landed => return self.landed(tick),
        };
        if outcome.is_some() {
            *self = Self::default();
        }
        outcome
    }

    /// A tick from touchdown on: hit while the landing is open is a landing hit; once it is over, and its
    /// player is seen with control, the landing was let go. The landing is open on the ticks that are priced,
    /// touchdown up to the tick before a crouching guard (or, for a throw, acting) is first possible: the
    /// tick of touchdown is seen at 0, and a hit on touchdown + s is seen at s, the same tick, since its own
    /// body is shown as the tick left it. A hit on touchdown + `open_for` met a player that could have
    /// guarded it crouching: the fight lets a held down and back guard a low there. A tick a pause holds its
    /// player on is no tick of its landing, which stands still with it: the clock waits, and a hit is still
    /// the landing's while it is open.
    fn landed(&mut self, tick: OwnLandingTick) -> Option<LandingOutcome> {
        let open = self.since_touchdown < self.open_for;
        if !tick.held {
            self.since_touchdown = self.since_touchdown.saturating_add(1);
        }
        let outcome = if tick.hit && open {
            Some(LandingOutcome::Hit)
        } else if !open && (tick.control || tick.hit || self.since_touchdown > MOST_LANDING_TICKS) {
            Some(LandingOutcome::Unhit)
        } else {
            None
        };
        if outcome.is_some() {
            *self = Self::default();
        }
        outcome
    }
}

/// A take-off a decision picked whose landing some start of the opponent's meets: its cell, and for how many
/// ticks from touchdown its landing is open. What setting about that decision opens as an opportunity.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct LandingToFollow {
    pub cell: u8,
    pub open_for: u8,
}

/// How many ticks a take-off set about now is given to leave the ground: the longest jump start
/// its character was measured to take, by its landing rehearsal in any direction (`landing_jumps`, the take-off
/// ticks of each rehearsed jump) or its catalog's jump arc (`arc_take_off`, when measured), and the ticks up is held
/// for a plain jump, since its jump start may begin as late as the last of them. Measured by neither: the most a
/// move's preparation is waited on, so that a jump start nobody measured is not taken for one never made; a bound
/// too long only puts off a settlement that counts nothing.
pub fn take_off_bound(
    landing_jumps: &[mugen_characters::landing_facts::JumpLanding],
    arc_take_off: Option<i32>,
) -> i32 {
    use mugen_characters::landing_facts::LandingSource;
    let rehearsed = landing_jumps
        .iter()
        .filter(|jump| jump.source != LandingSource::Prior)
        .map(|jump| jump.take_off_ticks);
    let longest = rehearsed
        .chain(arc_take_off)
        .filter(|ticks| *ticks > 0)
        .max()
        .unwrap_or(crate::execution::MOST_PREPARING_TICKS as i32);
    longest + crate::execution::JUMP_HOLD_TICKS as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_nothing_observed_the_estimate_is_the_prior() {
        let rates = LandingRates::default();
        for p0 in [0, 1, PROBABILITY_ONE / 33, PROBABILITY_ONE / 2, PROBABILITY_ONE] {
            for cell in 0..CELLS {
                assert_eq!(rates.estimate(cell, p0), p0);
            }
        }
    }

    #[test]
    fn after_two_swept_landings_and_eight_let_go_the_counts_follow_the_recurrence() {
        // The response plan's worked example: two hits then eight let go, p0 = 0.03.
        let mut rates = LandingRates::default();
        let cell = cell_of(TakeOff::Plain, false);
        let hits = [true, true, false, false, false, false, false, false, false, false];
        let n_expected = [16, 30, 43, 55, 66, 76, 85, 93, 101, 108];
        let k_expected = [16, 30, 27, 24, 22, 20, 18, 16, 14, 12];
        for (place, hit) in hits.iter().enumerate() {
            rates.opportunity(cell, *hit);
            assert_eq!(
                rates.counts(cell),
                (n_expected[place], k_expected[place]),
                "after {}",
                place + 1
            );
        }
        let p0 = PROBABILITY_ONE * 3 / 100;
        let estimate = rates.estimate(cell, p0) as f64 / PROBABILITY_ONE as f64;
        // (0.75 + 4 x 0.03) / (6.75 + 4) = 0.081.
        assert!((estimate - 0.081).abs() < 0.001, "{estimate}");
        // The other cells are untouched.
        for other in (0..CELLS).filter(|other| *other != cell) {
            assert_eq!(rates.counts(other), (0, 0));
        }
    }

    #[test]
    fn swept_landings_raise_the_estimate_and_landings_let_go_bring_it_down_toward_nothing() {
        let mut rates = LandingRates::default();
        let cell = cell_of(TakeOff::JumpIn, true);
        let p0 = PROBABILITY_ONE / 10;
        rates.opportunity(cell, true);
        let after_a_hit = rates.estimate(cell, p0);
        assert!(after_a_hit > p0);
        for _ in 0..40 {
            rates.opportunity(cell, false);
        }
        let (n, k) = rates.counts(cell);
        assert_eq!(k, 0, "rounding up lets an old hit fall to nothing");
        assert!((181..=192).contains(&n), "{n}: settles near twelve opportunities");
        assert!(rates.estimate(cell, p0) < p0);
    }

    fn tick(in_the_air: bool, hit: bool, control: bool) -> OwnLandingTick {
        OwnLandingTick {
            in_the_air,
            hit,
            control,
            acting: true,
            ..OwnLandingTick::default()
        }
    }

    /// A character whose jump start takes `ticks`, measured by its landing rehearsal.
    fn jump_starts_in(ticks: i32) -> [JumpLanding; 3] {
        let jump = JumpLanding {
            source: mugen_characters::landing_facts::LandingSource::Measured,
            take_off_ticks: ticks,
            ..JumpLanding::default()
        };
        [jump; 3]
    }

    use mugen_characters::landing_facts::JumpLanding;

    impl OwnLandingTick {
        fn with_being_hit(self) -> Self {
            Self {
                being_hit: true,
                ..self
            }
        }
    }

    /// The tick of a jump start: on the ground, no control, nothing else.
    fn in_its_jump_start() -> OwnLandingTick {
        tick(false, false, false)
    }

    #[test]
    fn the_bound_is_the_longest_measured_jump_start_and_the_hold_of_up() {
        let hold = crate::execution::JUMP_HOLD_TICKS as i32;
        assert_eq!(take_off_bound(&jump_starts_in(16), None), 16 + hold);
        assert_eq!(take_off_bound(&jump_starts_in(4), None), 4 + hold);
        // The longest of the rehearsal's directions and the catalog's arc.
        let mut mixed = jump_starts_in(4);
        mixed[2].take_off_ticks = 9;
        assert_eq!(take_off_bound(&mixed, Some(7)), 9 + hold);
        assert_eq!(take_off_bound(&mixed, Some(12)), 12 + hold);
        // A rehearsal that measured nothing says nothing; the arc then does, and with neither the bound is long.
        let unmeasured = [JumpLanding::default(); 3];
        assert_eq!(take_off_bound(&unmeasured, Some(16)), 16 + hold);
        assert_eq!(
            take_off_bound(&unmeasured, None),
            crate::execution::MOST_PREPARING_TICKS as i32 + hold
        );
    }

    #[test]
    fn a_decision_during_a_long_jump_start_leaves_the_landing_pending_and_it_settles_at_touchdown() {
        let jump_start = 16;
        let bound = take_off_bound(&jump_starts_in(jump_start), None);
        for hit_on_landing in [true, false] {
            let mut pending = PendingLanding::chosen_leaving_within(cell_of(TakeOff::Plain, false), 4, 1, bound);
            for tick_of_it in 1..jump_start {
                assert_eq!(pending.step(in_its_jump_start()), None);
                // The decision the end of the hold of up brings, and any other while the jump start runs.
                if tick_of_it == 6 || tick_of_it == 12 {
                    assert!(!pending.superseded(), "a decision during the jump start doesn't end it");
                    assert!(pending.is_starting());
                }
            }
            for _ in 0..30 {
                assert_eq!(
                    pending.step(tick(true, false, true)),
                    None,
                    "aloft, its bound no longer counts"
                );
            }
            assert!(!pending.superseded(), "nor a decision in the air");
            let outcome = if hit_on_landing {
                assert_eq!(pending.step(tick(false, false, true)), None);
                pending.step(tick(false, true, false))
            } else {
                (0..5).find_map(|_| pending.step(tick(false, false, true)))
            };
            let expected = if hit_on_landing {
                LandingOutcome::Hit
            } else {
                LandingOutcome::Unhit
            };
            assert_eq!(outcome, Some(expected));
            assert!(!pending.is_pending());
        }
        // Opened with no bound, the same take-off is dropped by the decision at the end of the hold of up.
        let mut unbounded = PendingLanding::chosen(cell_of(TakeOff::Plain, false), 4, 1);
        for _ in 1..=6 {
            assert_eq!(unbounded.step(in_its_jump_start()), None);
        }
        assert!(unbounded.superseded());
        assert!(!unbounded.is_pending());
    }

    #[test]
    fn a_take_off_replaced_before_it_leaves_the_ground_is_dropped() {
        let bound = take_off_bound(&jump_starts_in(16), None);
        let cell = cell_of(TakeOff::Plain, false);
        // Its jump start began, then its player is on the ground with control again.
        let mut given_up = PendingLanding::chosen_leaving_within(cell, 4, 0, bound);
        for _ in 0..3 {
            assert_eq!(given_up.step(in_its_jump_start()), None);
        }
        assert_eq!(given_up.step(tick(false, false, true)), Some(LandingOutcome::Replaced));
        assert!(!given_up.is_pending());
        // Its jump start turned into an attack, or a guard.
        let mut turned = PendingLanding::chosen_leaving_within(cell, 4, 0, bound);
        turned.step(in_its_jump_start());
        let attack = OwnLandingTick {
            attacking_or_guarding: true,
            ..in_its_jump_start()
        };
        assert_eq!(turned.step(attack), Some(LandingOutcome::Replaced));
        // Being hit by its state, with no hit struck on this tick, is no jump start and no other action: it waits.
        let mut held = PendingLanding::chosen_leaving_within(cell, 4, 0, bound);
        held.step(OwnLandingTick {
            being_hit: true,
            ..in_its_jump_start()
        });
        assert!(held.is_pending() && !held.is_starting());
        // Its jump start never began: still with control on the ground when the next decision comes.
        let mut never_began = PendingLanding::chosen_leaving_within(cell, 4, 0, bound);
        for _ in 0..6 {
            assert_eq!(never_began.step(tick(false, false, true)), None);
        }
        assert!(never_began.superseded());
        assert!(!never_began.is_pending());
        // Hit before it left: never left, bounded or not.
        let mut swept = PendingLanding::chosen_leaving_within(cell, 4, 0, bound);
        swept.step(in_its_jump_start());
        assert_eq!(swept.step(tick(false, true, false)), Some(LandingOutcome::NeverLeft));
        for outcome in [
            LandingOutcome::Replaced,
            LandingOutcome::NotMade,
            LandingOutcome::NeverLeft,
        ] {
            assert!(!outcome.is_opportunity());
        }
    }

    #[test]
    fn a_take_off_that_never_leaves_is_settled_as_never_left_after_its_jump_start_and_the_hold() {
        for jump_start in [4, 16] {
            let bound = take_off_bound(&jump_starts_in(jump_start), None);
            let mut stuck = PendingLanding::chosen_leaving_within(cell_of(TakeOff::JumpIn, false), 4, 0, bound);
            for tick_of_it in 1..bound {
                assert_eq!(stuck.step(in_its_jump_start()), None, "tick {tick_of_it} of {bound}");
                assert!(!stuck.superseded());
            }
            assert_eq!(stuck.step(in_its_jump_start()), Some(LandingOutcome::NotMade));
            assert!(!stuck.is_pending());
            // A jump start that begins late (a freeze, control back late) is given the whole bound from its first tick.
            let mut later = PendingLanding::chosen_leaving_within(cell_of(TakeOff::Plain, false), 4, 0, bound);
            for _ in 0..12 {
                assert_eq!(later.step(tick(false, false, true)), None);
                assert_eq!(later.step(tick(false, false, false).with_being_hit()), None);
            }
            assert!(!later.is_starting());
            for _ in 1..bound {
                assert_eq!(later.step(in_its_jump_start()), None);
            }
            assert_eq!(later.step(in_its_jump_start()), Some(LandingOutcome::NotMade));
            // Ticks a pause holds it on don't count.
            let mut paused = PendingLanding::chosen_leaving_within(cell_of(TakeOff::Plain, false), 4, 0, bound);
            paused.step(in_its_jump_start());
            for _ in 0..3 * bound {
                assert_eq!(
                    paused.step(OwnLandingTick {
                        held: true,
                        ..in_its_jump_start()
                    }),
                    None
                );
            }
            for _ in 2..bound {
                assert_eq!(paused.step(in_its_jump_start()), None);
            }
            assert_eq!(paused.step(in_its_jump_start()), Some(LandingOutcome::NotMade));
            // Leaving on the last tick of the bound is leaving.
            let mut late = PendingLanding::chosen_leaving_within(cell_of(TakeOff::JumpIn, false), 4, 0, bound);
            for _ in 1..bound {
                late.step(in_its_jump_start());
            }
            assert_eq!(late.step(tick(true, false, false)), None);
            assert!(late.is_pending() && !late.is_starting());
        }
    }

    #[test]
    fn a_bounded_landing_keeps_whose_it_was() {
        for record in 0..crate::ENEMIES_SEEN {
            for cell in 0..CELLS {
                let mut pending = PendingLanding::chosen_leaving_within(cell, 4, record, 22);
                assert_eq!((pending.cell(), pending.record()), (cell, record));
                pending.step(in_its_jump_start());
                assert_eq!(
                    (pending.cell(), pending.record()),
                    (cell, record),
                    "through its jump start"
                );
                for other in (0..crate::ENEMIES_SEEN).filter(|other| *other != record) {
                    pending.record_dropped(other);
                    assert!(pending.is_pending(), "another enemy's record");
                }
                pending.record_dropped(record);
                assert!(!pending.is_pending());
            }
        }
    }

    #[test]
    fn a_take_off_struck_aloft_is_no_landing_hit_and_a_hit_after_touchdown_is() {
        let mut struck = PendingLanding::chosen(0, 4, 0);
        assert_eq!(struck.step(tick(false, false, false)), None, "not up yet");
        assert_eq!(struck.step(tick(true, false, false)), None);
        assert_eq!(
            struck.step(tick(true, true, false)),
            Some(LandingOutcome::StruckBeforeLanding)
        );
        assert!(!struck.is_pending());
        let mut never = PendingLanding::chosen(0, 4, 0);
        assert_eq!(
            never.step(tick(false, true, false)),
            Some(LandingOutcome::NeverLeft),
            "swept before it left the ground"
        );
        let mut on_touchdown = PendingLanding::chosen(0, 4, 0);
        on_touchdown.step(tick(true, false, false));
        assert_eq!(
            on_touchdown.step(tick(false, true, false)),
            Some(LandingOutcome::Hit),
            "hit on the tick it is down"
        );
        let mut swept = PendingLanding::chosen(0, 4, 0);
        swept.step(tick(true, false, true));
        assert_eq!(
            swept.step(tick(false, false, false)),
            None,
            "touched down, no control yet"
        );
        assert_eq!(swept.step(tick(false, true, false)), Some(LandingOutcome::Hit));
        let mut let_go = PendingLanding::chosen(0, 4, 0);
        let_go.step(tick(true, false, true));
        // Control on touchdown is no end of it: a sweep meets it until a crouching guard is possible.
        for _ in 0..4 {
            assert_eq!(let_go.step(tick(false, false, true)), None);
        }
        assert_eq!(let_go.step(tick(false, false, true)), Some(LandingOutcome::Unhit));
    }

    #[test]
    fn a_landing_is_open_on_the_ticks_that_are_priced_and_no_later() {
        // Open four ticks: the stock landing, whose crouching guard is first possible on touchdown + 4.
        let open_for = 4;
        let after = |hit_on: u8| {
            let mut pending = PendingLanding::chosen(0, open_for, 0);
            pending.step(tick(true, false, true));
            for _ in 0..hit_on {
                assert_eq!(pending.step(tick(false, false, true)), None);
            }
            pending.step(tick(false, true, false))
        };
        assert_eq!(after(0), Some(LandingOutcome::Hit), "on touchdown");
        assert_eq!(
            after(3),
            Some(LandingOutcome::Hit),
            "on touchdown + 3, the last tick priced"
        );
        assert_eq!(
            after(4),
            Some(LandingOutcome::Unhit),
            "on touchdown + 4 it could have guarded crouching: let go"
        );
        // The priced interval for the same landing: a low active on touchdown + 3 only is met, one active on
        // touchdown + 4 only is not.
        let span = crate::planner::landing_exposure::LandingSpan {
            touchdown: 20,
            crouch_guard: open_for,
            act: 0,
            source: crate::planner::landing_exposure::SpanSource::Stock,
        };
        let lands_after = 5;
        let meets = |first_active: i32| {
            span.meeting_starts(crate::Commitment::Low, lands_after, 1)
                .contains(&(first_active - lands_after))
        };
        assert!(meets(span.touchdown) && meets(span.touchdown + open_for - 1));
        assert!(!meets(span.touchdown - 1) && !meets(span.touchdown + open_for));
    }

    #[test]
    fn a_pause_through_the_landing_holds_its_clock_and_the_hit_after_it_is_the_landings() {
        let open_for = 4;
        let mut pending = PendingLanding::chosen(0, open_for, 0);
        pending.step(tick(true, false, true));
        // Touchdown, then a pause as long as the whole landing and more, its player held through it.
        assert_eq!(pending.step(tick(false, false, false)), None);
        let held = OwnLandingTick {
            held: true,
            ..tick(false, false, false)
        };
        for _ in 0..open_for * 2 {
            assert_eq!(pending.step(held), None, "a held tick settles nothing");
        }
        // Released, it is swept on the next tick of its landing: the punished landing is a hit.
        assert_eq!(pending.step(tick(false, true, false)), Some(LandingOutcome::Hit));
        // Unheld, the same ticks would have let the landing go.
        let mut unheld = PendingLanding::chosen(0, open_for, 0);
        unheld.step(tick(true, false, true));
        for _ in 0..=open_for * 2 {
            assert_eq!(unheld.step(tick(false, false, false)), None);
        }
        assert_eq!(unheld.step(tick(false, true, false)), Some(LandingOutcome::Unhit));
    }

    #[test]
    fn a_landing_is_counted_for_the_record_it_was_opened_against_and_dropped_with_it() {
        let mut pending = PendingLanding::chosen(cell_of(TakeOff::JumpIn, true), 4, 1);
        assert_eq!(pending.cell(), cell_of(TakeOff::JumpIn, true));
        assert_eq!(pending.record(), 1);
        pending.record_dropped(0);
        assert!(pending.is_pending(), "another enemy's record");
        pending.record_dropped(1);
        assert!(!pending.is_pending());
        for record in 0..crate::ENEMIES_SEEN {
            for cell in 0..CELLS {
                let pending = PendingLanding::chosen(cell, 4, record);
                assert_eq!((pending.cell(), pending.record()), (cell, record));
            }
        }
    }

    #[test]
    fn a_round_that_ends_before_touchdown_settles_nothing_and_a_take_off_never_made_is_dropped() {
        let mut ended = PendingLanding::chosen(1, 4, 0);
        ended.step(tick(true, false, false));
        let over = OwnLandingTick {
            acting: false,
            ..tick(true, false, false)
        };
        assert_eq!(ended.step(over), None);
        assert!(!ended.is_pending());
        let mut dropped = PendingLanding::chosen(1, 4, 0);
        dropped.superseded();
        assert!(!dropped.is_pending());
        let mut up = PendingLanding::chosen(1, 4, 0);
        up.step(tick(true, false, false));
        up.superseded();
        assert!(up.is_pending(), "once up, a decision aloft doesn't end it");
    }
}
