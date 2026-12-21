//! How often a move of its own player's touches the opponent, as the fight bears out what its
//! measurement promised: a [`ContactCell`] for where the two were when it was begun, and a
//! [`ContactGuess`] of the one chosen, kept until what it did is seen.

use crate::planner::SURE;
use crate::Situation;

/// What a contact calibration of 1 is: a byte holds it, from [`LEAST_CALIBRATION`] to
/// [`MOST_CALIBRATION`].
pub const CALIBRATION_ONE: u8 = 64;
/// The least a move's chance of touching is taken to be of what its reach promises: an eighth.
pub const LEAST_CALIBRATION: u8 = CALIBRATION_ONE / 8;
/// The most: twice.
pub const MOST_CALIBRATION: u8 = CALIBRATION_ONE * 2;
/// What part of how far a guess was off each outcome moves the calibration by: a quarter.
const CALIBRATION_STEP_DIVISOR: i32 = 4;
/// What a move at the least calibration is weighed with, now and then, so that it can be seen
/// to touch once more: half of what its reach promises. What is kept stays where it was.
pub const RETRY_CALIBRATION: u8 = CALIBRATION_ONE / 2;
/// How long a computer player goes, after a move weighed with [`RETRY_CALIBRATION`] was set
/// about, before its decisions weigh each move at the least calibration so again: twenty
/// seconds of fighting. Every decision from then on does, until one such move is set about.
pub const RETRY_AFTER_TICKS: u32 = 1200;

/// Where each pool starts, in every cell, for what hits with the body and for what is fired:
/// at one, what the reach promises. A pool weighed lower than its moves turn out to touch makes
/// them tried less, and what isn't tried is never seen to touch, so a start below one would
/// never be corrected; the first attempts of this fight's moves against this opponent bring it
/// down where they miss. What touches less than promised in general is left uncorrected by
/// this start: first attempts on the development content touched about half as often as
/// promised within reach on the ground and a quarter as often in the air, for what hits with
/// the body. For what is fired too few were seen to say.
pub const START_CALIBRATION: u8 = CALIBRATION_ONE;
/// What a move's own calibration in a cell holds until an attempt of its own there was seen
/// through: none, so that it is weighed with what the pool holds.
const NO_ATTEMPT_OF_ITS_OWN: u8 = 0;

/// What an attack touches with, which tells apart how often it does: its player's body, which
/// has to meet the opponent where it is, or what it fires, which travels to where the opponent
/// comes to be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TouchedBy {
    Body,
    Fired,
}

impl TouchedBy {
    /// How many there are.
    pub const COUNT: usize = 2;

    /// What an attack touches with: what it fires when `fired`.
    pub fn of(fired: bool) -> Self {
        if fired {
            Self::Fired
        } else {
            Self::Body
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

/// Where the two players were when a move was begun, as far as its chance of touching goes:
/// the opponent on the ground or on its way through the air, and within what the move's reach
/// promises, or beyond it. A move that keeps missing someone in the air may still touch someone
/// standing. An opponent that stays aloft is in none ([`STAYING_ALOFT`](Self::STAYING_ALOFT)).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ContactCell(u8);

impl ContactCell {
    /// How many there are.
    pub const COUNT: usize = 4;
    /// Against an opponent that stays aloft, hovering or flying: what a jump does to a move's
    /// touching says nothing of it, nor what standing does. A move is weighed against it with
    /// what its reach promises, as the planner reads someone staying up, and what it comes to
    /// is learned nowhere.
    pub const STAYING_ALOFT: Self = Self(Self::COUNT as u8);

    /// The cell of a move begun with the opponent `in_the_air` or not, its reach promising
    /// `promised` of 256: within it from even chances up.
    pub fn of(in_the_air: bool, promised: i32) -> Self {
        let within = promised >= SURE / 2;
        Self((in_the_air as u8) << 1 | within as u8)
    }

    /// The cell of a move begun against the opponent `situation` shows, its reach promising
    /// `promised` of 256: none, [`STAYING_ALOFT`](Self::STAYING_ALOFT), against one that stays
    /// up.
    pub fn against(situation: &Situation, promised: i32) -> Self {
        if situation.they_are_aloft {
            return Self::STAYING_ALOFT;
        }
        Self::of(situation.they_are_in_the_air, promised)
    }

    /// Its place among the cells, and [`COUNT`](Self::COUNT) for none.
    pub fn index(self) -> usize {
        self.0 as usize
    }

    /// Its place among the cells calibrations are kept of: `None` against an opponent that
    /// stays aloft.
    fn calibrated(self) -> Option<usize> {
        (self.index() < Self::COUNT).then_some(self.index())
    }
}

/// What a decision guessed of whether the move it chose would touch, kept until that is seen.
/// No guess, for a plain action and for a move that hits nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ContactGuess {
    /// What the move's reach promised, of 256, before anything the fight showed of it was
    /// counted in. 0 for no guess.
    pub promised: u16,
    pub cell: ContactCell,
    /// It was weighed with [`RETRY_CALIBRATION`], its own being at the least.
    pub retried: bool,
}

/// How much more the decision that chose a move would have expected of it had it been sure to
/// touch, and had it been sure to miss, in the planner's score: what the move comes to is held
/// against what was expected of it once that is seen.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct GivenContact {
    pub if_touching: i16,
    pub if_missing: i16,
}

impl ContactGuess {
    pub fn is_made(&self) -> bool {
        self.promised > 0
    }
}

/// How many moves a [`ContactRecord`] keeps calibrations of. A catalog with more shares
/// places, the latest move seen through taking the place over.
const MOVES_CALIBRATED: usize = 64;

/// How often each move of its own player's touched one enemy, as against what its reach
/// promised, in each [`ContactCell`]: in 64ths, from an eighth to twice. Moved only by attempts
/// seen through to a touch or to a miss: what was cut short, or never came out, says nothing of
/// it. Kept with what is kept of that enemy, and only for this fight.
///
/// A move with no attempt of its own seen through in a cell is weighed there with the pool of
/// that cell, one for what hits with the body and one for what is fired, which starts at
/// [`START_CALIBRATION`]. The two are kept apart: what is fired travels to where the opponent
/// comes to be, and what hits with the body has to meet it where it is. The first attempt of each move in each cell moves the pool, and
/// starts the move's own from what the pool held before it; later attempts move only the
/// move's own, so that moves repeated because they work don't speak for those not tried.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ContactRecord {
    /// Which of the moves sharing a place holds it: the move's place in its catalog over
    /// [`MOVES_CALIBRATED`], one more, so that 0 is "no move".
    tags: [u8; MOVES_CALIBRATED],
    /// Each place's own calibrations, [`NO_ATTEMPT_OF_ITS_OWN`] in a cell until an attempt of
    /// the move that holds it was seen through there. A move that takes a place over starts
    /// with none.
    calibrations: [[u8; ContactCell::COUNT]; MOVES_CALIBRATED],
    /// The pools, by what touches and then by cell.
    pools: [[u8; ContactCell::COUNT]; TouchedBy::COUNT],
}

impl Default for ContactRecord {
    fn default() -> Self {
        Self {
            tags: [0; MOVES_CALIBRATED],
            calibrations: [[NO_ATTEMPT_OF_ITS_OWN; ContactCell::COUNT]; MOVES_CALIBRATED],
            pools: [[START_CALIBRATION; ContactCell::COUNT]; TouchedBy::COUNT],
        }
    }
}

/// How often a move touches as weighed for one decision: of 256, and whether that is the
/// retry of a move at the least ([`RETRY_CALIBRATION`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WeighedContact {
    pub chance: i32,
    pub retried: bool,
}

impl ContactRecord {
    fn tag_of(index: u16) -> u8 {
        ((index as usize / MOVES_CALIBRATED) as u8).wrapping_add(1)
    }

    /// The calibration the move at `index`, which touches with `by`, is weighed with in
    /// `cell`: its own, once an attempt of its own was seen through there, and the pool's
    /// before. One against an opponent that stays aloft.
    pub fn calibration(&self, index: u16, cell: ContactCell, by: TouchedBy) -> u8 {
        let Some(cell) = cell.calibrated() else {
            return CALIBRATION_ONE;
        };
        let place = index as usize % MOVES_CALIBRATED;
        let own = if self.tags[place] == Self::tag_of(index) {
            self.calibrations[place][cell]
        } else {
            NO_ATTEMPT_OF_ITS_OWN
        };
        if own == NO_ATTEMPT_OF_ITS_OWN {
            self.pools[by.index()][cell]
        } else {
            own
        }
    }

    /// The calibration of the move at `index` in `cell` from attempts of its own seen
    /// through there against this enemy; `None` while it has none (it is weighed with the pool then) and
    /// against an opponent that stays aloft.
    pub fn own_calibration(&self, index: u16, cell: ContactCell) -> Option<u8> {
        let cell = cell.calibrated()?;
        let place = index as usize % MOVES_CALIBRATED;
        let own = self.calibrations[place][cell];
        (self.tags[place] == Self::tag_of(index) && own != NO_ATTEMPT_OF_ITS_OWN).then_some(own)
    }

    /// How often the move at `index` is weighed to touch in `cell`, its reach promising
    /// `promised` of 256: as often as that was borne out, but at [`RETRY_CALIBRATION`]
    /// in a decision that is `retrying` while it is at the least there, so that the fight can
    /// show it touching again. What is kept stays: nothing comes to be trusted by not being
    /// tried.
    pub fn weighed(
        &self,
        index: u16,
        cell: ContactCell,
        by: TouchedBy,
        promised: i32,
        retrying: bool,
    ) -> WeighedContact {
        let calibration = self.calibration(index, cell, by);
        let retried = calibration <= LEAST_CALIBRATION && retrying;
        let used = if retried { RETRY_CALIBRATION } else { calibration };
        WeighedContact {
            chance: chance_with(used, promised),
            retried,
        }
    }

    /// An attempt at the move at `index`, which touches with `by`, begun in `cell`, its reach
    /// promising `promised` of 256, was seen through: it touched the enemy, hit or guarded, or
    /// it was over without. The first of the move's there moves the pool too, and its own
    /// starts from what the pool held before. One begun against an opponent that stays aloft
    /// moves nothing.
    pub fn touched_or_missed(&mut self, index: u16, cell: ContactCell, by: TouchedBy, promised: i32, touched: bool) {
        let Some(cell) = cell.calibrated() else {
            return;
        };
        let place = index as usize % MOVES_CALIBRATED;
        let tag = Self::tag_of(index);
        if self.tags[place] != tag {
            self.tags[place] = tag;
            self.calibrations[place] = [NO_ATTEMPT_OF_ITS_OWN; ContactCell::COUNT];
        }
        let own = &mut self.calibrations[place][cell];
        if *own == NO_ATTEMPT_OF_ITS_OWN {
            let pool = &mut self.pools[by.index()][cell];
            *own = *pool;
            *pool = calibrated(*pool, promised, touched);
        }
        *own = calibrated(*own, promised, touched);
    }

    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        for (tag, calibrations) in self.tags.iter().zip(&self.calibrations) {
            if *tag != 0 {
                fold(*tag as u32);
                fold(u32::from_le_bytes(*calibrations));
            }
        }
        for pool in &self.pools {
            fold(u32::from_le_bytes(*pool));
        }
    }
}

/// When a computer player's decisions weigh the moves found to touch least at
/// [`RETRY_CALIBRATION`]: from the tick that is due until one of them is set about. A decision
/// that picks something else spends nothing of it, nor one whose move isn't set about, its
/// hands slipping or its player getting up somewhere else than it was weighed for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct RetrySpan {
    due_at: u32,
}

impl RetrySpan {
    /// Whether a decision on tick `now` retries.
    pub fn is_due(self, now: u32) -> bool {
        now >= self.due_at
    }

    /// `contact` is what was guessed of the move set about on tick `now`: one weighed as a
    /// retry puts the next retrying decision [`RETRY_AFTER_TICKS`] away.
    pub fn set_about(&mut self, now: u32, contact: &ContactGuess) {
        if contact.retried {
            self.due_at = now + RETRY_AFTER_TICKS;
        }
    }

    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(self.due_at);
    }
}

/// A calibration moved by one outcome: `touched` or not, the move's reach having promised
/// `promised` of 256, a quarter of the way from what the calibration made of that to what
/// happened, and kept between [`LEAST_CALIBRATION`] and [`MOST_CALIBRATION`].
pub fn calibrated(calibration: u8, promised: i32, touched: bool) -> u8 {
    let guessed = chance_with(calibration, promised);
    let outcome = if touched { SURE } else { 0 };
    // A whole guess off moves it a quarter of one: SURE in 256ths is CALIBRATION_ONE in 64ths.
    let scale = SURE / CALIBRATION_ONE as i32 * CALIBRATION_STEP_DIVISOR;
    let moved = calibration as i32 + rounded_division(outcome - guessed, scale);
    moved.clamp(LEAST_CALIBRATION as i32, MOST_CALIBRATION as i32) as u8
}

/// What `promised` of 256 comes to with `calibration`: never more than sure.
pub fn chance_with(calibration: u8, promised: i32) -> i32 {
    (promised * calibration as i32 / CALIBRATION_ONE as i32).min(SURE)
}

/// `value` divided by `divisor`, to the nearest whole number, halves away from nothing: a
/// quarter step on whole numbers neither creeps up nor down.
fn rounded_division(value: i32, divisor: i32) -> i32 {
    let half = divisor / 2;
    if value >= 0 {
        (value + half) / divisor
    } else {
        (value - half) / divisor
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guess_that_was_right_leaves_the_calibration_where_it_was_in_expectation() {
        // An even chance, touching every other time.
        let mut calibration = CALIBRATION_ONE;
        let mut seen = Vec::new();
        for turn in 0..40 {
            calibration = calibrated(calibration, SURE / 2, turn % 2 == 0);
            seen.push(calibration as i32);
        }
        let mean = seen[8..].iter().sum::<i32>() / (seen.len() - 8) as i32;
        assert!(
            (mean - CALIBRATION_ONE as i32).abs() <= 4,
            "{mean} of {CALIBRATION_ONE}"
        );
    }

    #[test]
    fn four_misses_of_a_sure_move_bring_its_chance_to_about_a_third_and_a_touch_brings_it_up() {
        let mut calibration = CALIBRATION_ONE;
        for _ in 0..4 {
            calibration = calibrated(calibration, SURE, false);
        }
        let chance = chance_with(calibration, SURE);
        assert!(
            (SURE * 3 / 10..=SURE * 37 / 100).contains(&chance),
            "{chance} of {SURE}"
        );
        let touched = calibrated(calibration, SURE, true);
        assert!(chance_with(touched, SURE) > chance + SURE / 8);
    }

    #[test]
    fn a_calibration_stays_within_its_bounds() {
        let mut calibration = CALIBRATION_ONE;
        for _ in 0..100 {
            calibration = calibrated(calibration, SURE, false);
        }
        assert_eq!(calibration, LEAST_CALIBRATION);
        for _ in 0..100 {
            calibration = calibrated(calibration, SURE / 8, true);
        }
        assert_eq!(calibration, MOST_CALIBRATION);
    }

    /// What a record folds into.
    fn folded(record: &ContactRecord) -> Vec<u32> {
        let mut values = Vec::new();
        record.fold(|value| values.push(value));
        values
    }

    #[test]
    fn a_move_never_tried_in_a_cell_is_weighed_with_the_pool_which_starts_at_one() {
        let record = ContactRecord::default();
        let (ground, air) = (ContactCell::of(false, SURE), ContactCell::of(true, SURE));
        assert_eq!(record.calibration(8, ground, TouchedBy::Body), START_CALIBRATION);
        assert_eq!(record.calibration(8, air, TouchedBy::Body), START_CALIBRATION);
        assert_eq!(record.calibration(8, air, TouchedBy::Fired), START_CALIBRATION);
        let weighed = record.weighed(8, ground, TouchedBy::Body, SURE, false);
        assert_eq!(weighed.chance, chance_with(START_CALIBRATION, SURE));
    }

    #[test]
    fn the_first_attempt_of_a_move_in_a_cell_moves_the_pool_and_its_own_and_later_ones_only_its_own() {
        let mut record = ContactRecord::default();
        let cell = ContactCell::of(false, SURE);
        let start = START_CALIBRATION;
        let once = calibrated(start, SURE, false);
        record.touched_or_missed(8, cell, TouchedBy::Body, SURE, false);
        assert_eq!(
            record.calibration(8, cell, TouchedBy::Body),
            once,
            "its own, from the pool before"
        );
        assert_eq!(record.calibration(9, cell, TouchedBy::Body), once, "the pool");
        record.touched_or_missed(8, cell, TouchedBy::Body, SURE, false);
        assert_eq!(
            record.calibration(8, cell, TouchedBy::Body),
            calibrated(once, SURE, false)
        );
        assert_eq!(
            record.calibration(9, cell, TouchedBy::Body),
            once,
            "a second attempt leaves the pool"
        );
        // Another move's first moves the pool once more, and starts that move from it.
        record.touched_or_missed(10, cell, TouchedBy::Body, SURE, false);
        assert_eq!(
            record.calibration(11, cell, TouchedBy::Body),
            calibrated(once, SURE, false)
        );
        assert_eq!(
            record.calibration(10, cell, TouchedBy::Body),
            calibrated(once, SURE, false)
        );
        // Nothing else moved: another cell, what is fired, and another enemy's record.
        let air = ContactCell::of(true, SURE);
        assert_eq!(record.calibration(11, air, TouchedBy::Body), START_CALIBRATION);
        assert_eq!(record.calibration(11, cell, TouchedBy::Fired), START_CALIBRATION);
        assert_eq!(ContactRecord::default().calibration(11, cell, TouchedBy::Body), start);
    }

    #[test]
    fn a_move_that_takes_a_place_over_starts_from_the_pool_again() {
        let mut record = ContactRecord::default();
        let cell = ContactCell::of(true, SURE);
        for _ in 0..4 {
            record.touched_or_missed(8, cell, TouchedBy::Fired, SURE, false);
        }
        let pool = calibrated(START_CALIBRATION, SURE, false);
        assert!(record.calibration(8, cell, TouchedBy::Fired) < pool);
        let sharing = 8 + MOVES_CALIBRATED as u16;
        assert_eq!(record.calibration(sharing, cell, TouchedBy::Fired), pool);
        record.touched_or_missed(sharing, cell, TouchedBy::Fired, SURE, true);
        assert_eq!(
            record.calibration(sharing, cell, TouchedBy::Fired),
            calibrated(pool, SURE, true)
        );
        assert_eq!(
            record.calibration(8, cell, TouchedBy::Fired),
            calibrated(pool, SURE, true),
            "the move that lost its place is weighed with the pool again"
        );
    }

    #[test]
    fn what_a_record_keeps_is_folded() {
        let cell = ContactCell::of(false, SURE);
        let mut record = ContactRecord::default();
        let before = folded(&record);
        record.touched_or_missed(3, cell, TouchedBy::Fired, SURE, false);
        let after = folded(&record);
        assert_ne!(before, after);
        // The pool alone, its move's own being the same.
        let mut pooled = record;
        pooled.pools[TouchedBy::Fired.index()][cell.index()] = MOST_CALIBRATION;
        assert_ne!(folded(&pooled), after);
    }

    #[test]
    fn a_move_at_the_least_is_weighed_higher_when_retried_and_nothing_kept_changes() {
        let mut record = ContactRecord::default();
        let cell = ContactCell::of(false, SURE);
        let by = TouchedBy::Fired;
        for _ in 0..20 {
            record.touched_or_missed(2, cell, by, SURE, false);
        }
        assert_eq!(record.calibration(2, cell, by), LEAST_CALIBRATION);
        let retried = record.weighed(2, cell, by, SURE, true);
        assert_eq!(
            retried,
            WeighedContact {
                chance: chance_with(RETRY_CALIBRATION, SURE),
                retried: true
            }
        );
        assert_eq!(record.calibration(2, cell, by), LEAST_CALIBRATION, "what is kept stays");
        let not_yet = record.weighed(2, cell, by, SURE, false);
        assert_eq!(
            not_yet,
            WeighedContact {
                chance: chance_with(LEAST_CALIBRATION, SURE),
                retried: false
            }
        );
        // A move that isn't at the least is weighed as it stands: with the pool, which its
        // first miss moved once.
        let fresh = record.weighed(3, cell, by, SURE, true);
        assert_eq!(
            fresh,
            WeighedContact {
                chance: chance_with(calibrated(START_CALIBRATION, SURE, false), SURE),
                retried: false
            }
        );
    }

    #[test]
    fn an_opponent_that_stays_aloft_is_in_no_cell_and_one_on_its_way_through_the_air_is() {
        let jumping = Situation {
            they_are_in_the_air: true,
            ..Situation::default()
        };
        let hovering = Situation {
            they_are_aloft: true,
            ..jumping
        };
        assert_eq!(ContactCell::against(&jumping, SURE), ContactCell::of(true, SURE));
        assert_eq!(ContactCell::against(&hovering, SURE), ContactCell::STAYING_ALOFT);
        // A jump's miss moves the air pool.
        let mut record = ContactRecord::default();
        let air = ContactCell::against(&jumping, SURE);
        record.touched_or_missed(8, air, TouchedBy::Body, SURE, false);
        assert!(record.calibration(9, air, TouchedBy::Body) < START_CALIBRATION);
    }

    #[test]
    fn against_an_opponent_that_stays_aloft_nothing_is_learned_and_moves_are_weighed_as_promised() {
        let mut record = ContactRecord::default();
        let air = ContactCell::of(true, SURE);
        for _ in 0..8 {
            record.touched_or_missed(8, air, TouchedBy::Body, SURE, false);
        }
        record.touched_or_missed(9, air, TouchedBy::Body, SURE, false);
        let learned = record;
        assert!(record.calibration(8, air, TouchedBy::Body) < START_CALIBRATION / 2);
        record.touched_or_missed(8, ContactCell::STAYING_ALOFT, TouchedBy::Body, SURE, false);
        record.touched_or_missed(10, ContactCell::STAYING_ALOFT, TouchedBy::Body, SURE, true);
        assert_eq!(record, learned, "nothing of the record moved");
        // Weighed uncorrected, however low the move's own and the pool are.
        for index in [8, 10] {
            let weighed = record.weighed(index, ContactCell::STAYING_ALOFT, TouchedBy::Body, SURE / 2, true);
            assert_eq!(
                weighed,
                WeighedContact {
                    chance: SURE / 2,
                    retried: false
                }
            );
        }
    }

    #[test]
    fn the_cells_tell_the_air_and_the_ground_and_within_and_beyond_apart() {
        let cells = [
            ContactCell::of(false, SURE),
            ContactCell::of(false, SURE / 4),
            ContactCell::of(true, SURE),
            ContactCell::of(true, SURE / 4),
        ];
        for (place, cell) in cells.iter().enumerate() {
            for other in &cells[place + 1..] {
                assert_ne!(cell.index(), other.index());
            }
        }
    }

    #[test]
    fn retries_go_on_until_a_retried_move_is_set_about() {
        let mut span = RetrySpan::default();
        assert!(span.is_due(0));
        // Something else was set about: the next decision still retries.
        span.set_about(10, &ContactGuess::default());
        span.set_about(
            20,
            &ContactGuess {
                promised: SURE as u16,
                ..ContactGuess::default()
            },
        );
        assert!(span.is_due(21));
        // A retried move was: none retries until the span is over.
        span.set_about(
            30,
            &ContactGuess {
                promised: SURE as u16,
                retried: true,
                ..ContactGuess::default()
            },
        );
        assert!(!span.is_due(31));
        assert!(!span.is_due(30 + RETRY_AFTER_TICKS - 1));
        assert!(span.is_due(30 + RETRY_AFTER_TICKS));
    }
}
