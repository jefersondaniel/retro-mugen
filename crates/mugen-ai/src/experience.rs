//! What a computer player finds out by acting: [`MoveExperience`], what a move of its own
//! character turned out to do, and [`ActionValues`], how far off its expectations were against
//! this opponent.
//!
//! The first is knowledge of its own character that its files didn't give, and every computer
//! player keeps it: how often a move's buttons lead to its state, what a hit of it takes, and
//! how far setting about it has come from what was expected of it as it went, in this fight.
//! A rehearsal measures a move against a copy that stands still; a move that keeps being
//! beaten to it is worth what it comes to. How often a move touched is kept of each enemy, in
//! its record ([`ContactRecord`](crate::ContactRecord)). The second is learning about the
//! opponent, kept only by one that learns.

use mugen_characters::{AttackLevel, AttackProfile};

use crate::planner::SURE;
use crate::{Action, TacticalContext, POWER_LEVEL};

/// How many moves experience is kept of at once. A move is looked for from the place its catalog
/// index falls on, counted round this many, and on along the places after it: a catalog this
/// long or shorter has every move in its own place. A longer one has its moves share the places
/// for as long as any is free; once none is, a move pressed for the first time takes the place of
/// the move pressed least ([`MoveExperiences::tried`]).
const MOVES_REMEMBERED: usize = 64;
/// A move tried this often is known well enough to be judged by what it did.
pub const WELL_TRIED: u8 = 3;
/// Counts are halved when one reaches this, so that old tries fade.
const MOST_COUNTED: u8 = 200;

/// What part of a difference each new outcome moves an estimate by: an eighth.
const LEARNING_DIVISOR: i32 = 8;
/// How far an expectation can be corrected, either way.
const MOST_CORRECTION: i32 = 512;
/// A correction is used once this many outcomes are behind it.
const LEAST_OUTCOMES: u8 = 3;
/// The most a miss is counted as, so that the running means of misses fit their cells.
const MOST_MISS: i32 = 4096;
/// How far what a move was expected to come to can be corrected by what it came to, either
/// way: as far as a miss is counted. A move measured to take half a life bar that takes
/// nothing is off by that much.
const MOST_MOVE_CORRECTION: i32 = MOST_MISS;
/// What part of how far it was off each outcome moves what a move is expected to come to, from
/// the first: a quarter.
const MOVE_CORRECTION_DIVISOR: i32 = 4;
/// What part of the way to sure, or to nothing, each press moves how often a move's buttons
/// are taken to lead to its state: a quarter.
const COMES_OUT_STEP_DIVISOR: i32 = 4;
/// The least a move's buttons are taken to lead to its state, however often they didn't: an
/// eighth, so that what was pressed while something else ran isn't held against it for good.
const LEAST_COMING_OUT: i32 = SURE / 8;

/// What a move turned out to do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MoveExperience {
    /// The move's place in its catalog, one more than it is, so that 0 is "no move".
    key: u16,
    /// How often its buttons were pressed, and how often its state was then entered.
    pub attempted: u8,
    pub accepted: u8,
    /// How often its buttons are taken to lead to its state, of [`SURE`]: sure until they
    /// were pressed, then a quarter of the way to sure each time they did, and a quarter less
    /// each time they led elsewhere or nowhere, never below [`LEAST_COMING_OUT`].
    comes_out: u16,
    /// How often it then hit, and how often it was guarded.
    pub hit: u8,
    pub guarded: u8,
    /// What it took when it hit, in thousandths of the opponent's life. 0 until it has.
    pub damage: u16,
    /// How far what setting about it came to was from what was expected of it as it went: once
    /// what came of its buttons and of its reach was seen, the part of what it came to that
    /// those don't say. A quarter of the way each time, from the first.
    fared: i16,
}

impl Default for MoveExperience {
    fn default() -> Self {
        Self {
            key: 0,
            attempted: 0,
            accepted: 0,
            comes_out: SURE as u16,
            hit: 0,
            guarded: 0,
            damage: 0,
            fared: 0,
        }
    }
}

impl MoveExperience {
    /// How often its buttons lead to its state, of 256. A move never tried is trusted.
    pub fn acceptance(&self) -> i32 {
        self.comes_out as i32
    }

    pub fn is_well_tried(&self) -> bool {
        self.accepted >= WELL_TRIED
    }

    /// What to add to what setting about it is expected to come to: how far off that was the
    /// times it was set about in this fight, once what was seen of its buttons and its reach
    /// was taken into account.
    pub fn correction(&self) -> i32 {
        self.fared as i32
    }
}

/// What each move turned out to do.
///
/// Every move kept is found by its own key, never by its place alone. A search for a move starts
/// at the place its catalog index falls on and goes on along the places after it. A move that
/// holds no place takes the first free one on its way, and on that way takes the place of any
/// move nearer its own start than it would be, which goes on in its stead: so a move not kept is
/// known to be missing as soon as a move nearer its start than it would be is met. A catalog of
/// no more than [`MOVES_REMEMBERED`] moves never moves anything: each is in the place of its
/// index, found at the first look.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MoveExperiences {
    moves: [MoveExperience; MOVES_REMEMBERED],
    /// At what levels of the bar each move whose power couldn't be read is tried again, by the
    /// move's place among `moves`: a byte beside each experience, which moves with its move and
    /// is given up with it.
    power_levels: [PowerLevels; MOVES_REMEMBERED],
}

impl Default for MoveExperiences {
    fn default() -> Self {
        Self {
            moves: [MoveExperience::default(); MOVES_REMEMBERED],
            power_levels: [PowerLevels::default(); MOVES_REMEMBERED],
        }
    }
}

/// The most levels of the power bar told apart: as many as four bits hold with 0 kept for
/// "never", more than a bar is known to hold. More is taken as this many.
const MOST_LEVELS_TOLD: u8 = 14;
/// How many bits each of the two levels in [`PowerLevels`] takes.
const LEVEL_BITS: u32 = 4;
/// What of a byte is one of the two levels in [`PowerLevels`].
const LEVEL_MASK: u8 = (1 << LEVEL_BITS) - 1;
/// How many levels of the bar a hyper attack whose power need or cost couldn't be read waits
/// for before it is first tried: one, what such an attack is mostly paid with. A starting
/// policy.
const HYPER_LEVELS_BEFORE_EVIDENCE: u8 = 1;

/// The level of the power bar that `power` shows: whole levels, which is what a player sees of
/// their power and what the screen's bar counts by.
pub fn level_shown(power: i32) -> u8 {
    (power / POWER_LEVEL).clamp(0, MOST_LEVELS_TOLD as i32) as u8
}

/// The level of the bar a move whose power need or cost couldn't be read waits for before it
/// is first tried, by what it hits with, whether what its triggers ask of power to enter it is
/// what couldn't be read (`need_unread`), and all the power its player's bar holds
/// (`power_maximum`). "Couldn't be read" means its files do make it depend on power, in a way
/// that couldn't be read: so a hyper attack that asks for power it couldn't be read for, which
/// is mostly a level, waits for one, and any other move is tried at once. What a state adds or
/// sets of power once entered may be power gained, and puts nothing off. A bar that can't hold a
/// level waits for nothing. Only when the move is first tried is put off by this; nothing is
/// taken off what it can do.
pub fn levels_before_first_try(attack: Option<&AttackProfile>, need_unread: bool, power_maximum: i32) -> u8 {
    let hyper = attack.is_some_and(|attack| attack.level == AttackLevel::Hyper);
    if hyper && need_unread && power_maximum >= POWER_LEVEL {
        HYPER_LEVELS_BEFORE_EVIDENCE
    } else {
        0
    }
}

/// When a move whose power need or cost couldn't be read is tried again, from what came of it
/// in this fight, in levels of the bar as its player saw them when it was chosen: the least
/// level its buttons led to it with, in the low four bits, and the most they led nowhere with,
/// in the high four, each one more than it is so that 0 is "never". Why they led nowhere isn't
/// known: these say only at what level another try is worth making, not what the move needs.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct PowerLevels(u8);

impl PowerLevels {
    /// The least level shown its buttons led to it with.
    fn came_out_at(self) -> Option<u8> {
        (self.0 & LEVEL_MASK).checked_sub(1)
    }

    /// The most level shown its buttons led nowhere with.
    fn short_at(self) -> Option<u8> {
        (self.0 >> LEVEL_BITS).checked_sub(1)
    }

    fn of(came_out_at: Option<u8>, short_at: Option<u8>) -> Self {
        let stored = |level: Option<u8>| level.map_or(0, |level| level.min(MOST_LEVELS_TOLD) + 1);
        Self(stored(came_out_at) | stored(short_at) << LEVEL_BITS)
    }

    /// Whether it is tried again with `level` shown: at a level it came out at or above, yes;
    /// at one it led nowhere at or below, no; at any other, if that is no less than
    /// `before_first_try`.
    fn allows(self, level: u8, before_first_try: u8) -> bool {
        if self.came_out_at().is_some_and(|came_out| level >= came_out) {
            return true;
        }
        if self.short_at().is_some_and(|short| level <= short) {
            return false;
        }
        level >= before_first_try
    }
}

/// The place a search for the move at `index` starts from.
fn start_of(index: u16) -> usize {
    index as usize % MOVES_REMEMBERED
}

/// How many places past where its search starts the move kept as `key` is held in `place`.
fn distance_from_start(place: usize, key: u16) -> usize {
    (place + MOVES_REMEMBERED - start_of(key - 1)) % MOVES_REMEMBERED
}

/// The place after `place`, round the end.
fn next_place(place: usize) -> usize {
    (place + 1) % MOVES_REMEMBERED
}

impl MoveExperiences {
    /// What is known of the move at `index` of its catalog. Nothing, for one never tried.
    pub fn of(&self, index: u16) -> MoveExperience {
        self.place_held(index)
            .map_or_else(MoveExperience::default, |place| self.moves[place])
    }

    /// The place the move at `index` holds, if any. A catalog of no more than
    /// [`MOVES_REMEMBERED`] moves finds it, or finds it missing, at the first place looked at.
    fn place_held(&self, index: u16) -> Option<usize> {
        let key = index + 1;
        let mut place = start_of(index);
        for distance in 0..MOVES_REMEMBERED {
            let held = self.moves[place].key;
            if held == key {
                return Some(place);
            }
            // Had it been kept, it would have been put before a move that is nearer its start.
            if held == 0 || distance_from_start(place, held) < distance {
                return None;
            }
            place = next_place(place);
        }
        None
    }

    /// The place of the move at `index`, whose buttons were pressed: the one it holds, or a free
    /// one, or, when every place holds a move, the place of the move whose buttons were pressed
    /// least in this fight, given up with all that was kept of it. That is a move it used least,
    /// so that the moves its play is made of keep what they taught it, whatever it did last; the
    /// cost falls on its rarest moves, which may in turn give their places up to the next move
    /// pressed for the first time. Of moves pressed equally little, the first from where this
    /// one's search starts gives up its place.
    fn place_taken(&mut self, index: u16) -> usize {
        if let Some(place) = self.place_held(index) {
            return place;
        }
        if !self.has_a_free_place() {
            let start = start_of(index);
            let least_tried = (0..MOVES_REMEMBERED)
                .map(|step| (start + step) % MOVES_REMEMBERED)
                .min_by_key(|&place| self.moves[place].attempted)
                .unwrap_or(start);
            self.give_up(least_tried);
        }
        self.settle(index)
    }

    /// The place to learn an outcome of the move at `index` in: the one it holds, or a free one.
    /// An outcome isn't a press: it takes no move's place. One that comes after its move's place
    /// was given up, while what came of it was awaited, is dropped: what it says is of that
    /// move, and nothing of the move that took the place.
    fn place_for_an_outcome(&mut self, index: u16) -> Option<usize> {
        match self.place_held(index) {
            Some(place) => Some(place),
            None if self.has_a_free_place() => Some(self.settle(index)),
            None => None,
        }
    }

    fn has_a_free_place(&self) -> bool {
        self.moves.iter().any(|experience| experience.key == 0)
    }

    /// Puts the move at `index`, which holds no place, in the first free place from where its
    /// search starts, moving along any move it passes that is nearer its own start than this
    /// one would be, to the next such place on: the place it gets. There must be a free place.
    fn settle(&mut self, index: u16) -> usize {
        let mut carried = (
            MoveExperience {
                key: index + 1,
                ..MoveExperience::default()
            },
            PowerLevels::default(),
        );
        let mut carried_distance = 0;
        let mut settled = None;
        let mut place = start_of(index);
        loop {
            let resident = self.moves[place];
            if resident.key == 0 {
                (self.moves[place], self.power_levels[place]) = carried;
                return settled.unwrap_or(place);
            }
            let resident_distance = distance_from_start(place, resident.key);
            if resident_distance < carried_distance {
                let displaced = (resident, self.power_levels[place]);
                (self.moves[place], self.power_levels[place]) = carried;
                carried = displaced;
                carried_distance = resident_distance;
                settled.get_or_insert(place);
            }
            place = next_place(place);
            carried_distance += 1;
        }
    }

    /// Forgets the move in `place` with all that was kept of it, moving back the moves after it
    /// that are past their search's start, so that each is still found from there.
    fn give_up(&mut self, place: usize) {
        let mut emptied = place;
        for _ in 1..MOVES_REMEMBERED {
            let next = next_place(emptied);
            let resident = self.moves[next];
            if resident.key == 0 || distance_from_start(next, resident.key) == 0 {
                break;
            }
            self.moves[emptied] = resident;
            self.power_levels[emptied] = self.power_levels[next];
            emptied = next;
        }
        self.moves[emptied] = MoveExperience::default();
        self.power_levels[emptied] = PowerLevels::default();
    }

    /// The move's buttons were pressed, and its state was entered or wasn't.
    pub fn tried(&mut self, index: u16, accepted: bool) {
        let place = self.place_taken(index);
        let experience = &mut self.moves[place];
        if experience.attempted >= MOST_COUNTED {
            experience.attempted /= 2;
            experience.accepted /= 2;
        }
        experience.attempted += 1;
        experience.accepted += accepted as u8;
        let before = experience.comes_out as i32;
        let after = if accepted {
            // Up to sure, however near it is: a quarter of the way, rounded up.
            before + (SURE - before + COMES_OUT_STEP_DIVISOR - 1) / COMES_OUT_STEP_DIVISOR
        } else {
            (before - before / COMES_OUT_STEP_DIVISOR).max(LEAST_COMING_OUT)
        };
        experience.comes_out = after as u16;
    }

    /// The buttons of the move at `index`, whose power need or cost couldn't be read, were
    /// pressed with `level` of the bar shown, and led to it or didn't. Either counts for its
    /// coming out as any move's press does: why it led nowhere isn't known. Besides, it is tried
    /// again at any level at or above one it came out at, and, after it led nowhere, at no
    /// level up to that one below those: so it is pressed for nothing at most once a level of
    /// the bar, and then as often as its coming out lets it.
    pub fn tried_with_power(&mut self, index: u16, accepted: bool, level: u8) {
        let level = level.min(MOST_LEVELS_TOLD);
        let place = self.place_taken(index);
        let levels = self.power_levels[place];
        let (came_out_at, short_at) = (levels.came_out_at(), levels.short_at());
        self.power_levels[place] = if accepted {
            PowerLevels::of(
                Some(came_out_at.map_or(level, |came_out| came_out.min(level))),
                short_at,
            )
        } else {
            PowerLevels::of(came_out_at, Some(short_at.map_or(level, |short| short.max(level))))
        };
        self.tried(index, accepted);
    }

    /// Whether the move at `index`, whose power need or cost couldn't be read, is tried with
    /// `level` of the bar shown, as far as this fight showed ([`tried_with_power`]). Where it
    /// showed nothing, if the level is no less than `before_first_try`
    /// ([`levels_before_first_try`]).
    ///
    /// [`tried_with_power`]: Self::tried_with_power
    pub fn power_allows(&self, index: u16, level: u8, before_first_try: u8) -> bool {
        let levels = self.power_levels_of(index);
        levels.allows(level.min(MOST_LEVELS_TOLD), before_first_try)
    }

    /// The least level of the bar shown that the buttons of the move at `index`, whose power
    /// need or cost couldn't be read, were seen to lead to it with in this fight
    /// ([`tried_with_power`]). `None` where they weren't, or no level was told.
    ///
    /// [`tried_with_power`]: Self::tried_with_power
    pub fn came_out_at(&self, index: u16) -> Option<u8> {
        self.power_levels_of(index).came_out_at()
    }

    fn power_levels_of(&self, index: u16) -> PowerLevels {
        self.place_held(index)
            .map_or_else(PowerLevels::default, |place| self.power_levels[place])
    }

    /// The move ran its course: `dealt` is what it took, in thousandths of the opponent's
    /// life, and `guarded` whether it touched without taking more than a guard lets through.
    /// Dropped when the move's place was given up meanwhile (`place_for_an_outcome`).
    pub fn finished(&mut self, index: u16, dealt: i32, touched: bool) {
        let Some(place) = self.place_for_an_outcome(index) else {
            return;
        };
        let experience = &mut self.moves[place];
        if experience.hit.max(experience.guarded) >= MOST_COUNTED {
            experience.hit /= 2;
            experience.guarded /= 2;
        }
        if dealt > 0 {
            let known = experience.damage as i32;
            let moved = if experience.hit == 0 {
                dealt
            } else {
                known + (dealt - known) / LEARNING_DIVISOR
            };
            experience.damage = moved.clamp(0, u16::MAX as i32) as u16;
            experience.hit += 1;
        } else if touched {
            experience.guarded += 1;
        }
    }

    /// Setting about the move came to `off_by` more than was expected of it as it went: the
    /// correction moves a quarter of the way there, and no farther from nothing than a miss is
    /// counted as. Dropped when the move's place was given up meanwhile
    /// (`place_for_an_outcome`).
    pub fn came_to(&mut self, index: u16, off_by: i32) {
        let Some(place) = self.place_for_an_outcome(index) else {
            return;
        };
        let experience = &mut self.moves[place];
        let value = experience.fared as i32;
        let moved = value + (off_by - value) / MOVE_CORRECTION_DIVISOR;
        experience.fared = moved.clamp(-MOST_MOVE_CORRECTION, MOST_MOVE_CORRECTION) as i16;
    }

    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        let kept = self.moves.iter().zip(&self.power_levels);
        for (experience, levels) in kept.filter(|(experience, _)| experience.key != 0) {
            fold((experience.key as u32) << 16 | (experience.attempted as u32) << 8 | experience.accepted as u32);
            fold((experience.damage as u32) << 16 | (experience.hit as u32) << 8 | experience.guarded as u32);
            fold((experience.comes_out as u32) << 16 | experience.fared as u16 as u32);
            // Only a move whose power couldn't be read learns any.
            if levels.0 != 0 {
                fold((experience.key as u32) << 16 | levels.0 as u32);
            }
        }
    }
}

/// A correction, how many outcomes are behind it, and whether it has been earning its keep:
/// how far off expectations were lately as they stood, and as it would have corrected them,
/// each scored before the outcome was learned from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Correction {
    value: i16,
    outcomes: u8,
    miss_without: u16,
    miss_with: u16,
    /// As much of it as is used, worked out each time it learns: every decision asks it for
    /// every candidate.
    used: i16,
}

impl Correction {
    /// Scores it against `off_by`, which is how far off the expectation was, then moves it an
    /// eighth of the way there, and no farther from nothing than `most`.
    fn learn(&mut self, off_by: i32, most: i32) {
        let value = self.value as i32;
        self.miss_without = toward(self.miss_without, off_by.abs());
        self.miss_with = toward(self.miss_with, (off_by - value).abs());
        let moved = value + (off_by - value) / LEARNING_DIVISOR;
        self.value = moved.clamp(-most, most) as i16;
        self.outcomes = self.outcomes.saturating_add(1);
        self.used = self.worth_using() as i16;
    }

    fn fold(&self, mut fold: impl FnMut(u32)) {
        fold((self.value as u16 as u32) << 8 | self.outcomes as u32);
        fold((self.miss_without as u32) << 16 | self.miss_with as u32);
    }

    /// As much of it as it has shown to be worth: all of it when expectations corrected by it
    /// were never off, none when they were off by as much as without it. What only follows
    /// luck from one outcome to the next misses as often as it helps, and is left out.
    fn used(&self) -> i32 {
        self.used as i32
    }

    fn worth_using(&self) -> i32 {
        let (without, with) = (self.miss_without as i32, self.miss_with as i32);
        if self.outcomes < LEAST_OUTCOMES || with >= without {
            return 0;
        }
        self.value as i32 * (without - with) / without
    }
}

/// A running mean of misses, an eighth of the way to the newest.
fn toward(mean: u16, miss: i32) -> u16 {
    let mean = mean as i32;
    (mean + (miss.min(MOST_MISS) - mean) / LEARNING_DIVISOR) as u16
}

/// How far off the computer's expectations have been against this opponent: one correction for
/// each kind of action in each situation. It starts at nothing, and only what was chosen and
/// seen through is learned from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ActionValues {
    corrections: [[Correction; Action::KINDS]; TacticalContext::COUNT],
    /// How many outcomes were learned from.
    pub outcomes: u32,
}

impl Default for ActionValues {
    fn default() -> Self {
        Self {
            corrections: [[Correction::default(); Action::KINDS]; TacticalContext::COUNT],
            outcomes: 0,
        }
    }
}

impl ActionValues {
    /// What to add to what an action of `kind` is expected to be worth in `context`.
    pub fn correction(&self, context: TacticalContext, kind: usize) -> i32 {
        self.corrections[context.index()][kind % Action::KINDS].used()
    }

    /// An action of `kind` chosen in `context` was expected to be worth `expected`, before any
    /// correction, and turned out worth `actual`.
    pub fn learn(&mut self, context: TacticalContext, kind: usize, expected: i32, actual: i32) {
        self.corrections[context.index()][kind % Action::KINDS].learn(actual - expected, MOST_CORRECTION);
        self.outcomes += 1;
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        for correction in self.corrections.iter().flatten() {
            correction.fold(&mut fold);
        }
        fold(self.outcomes);
    }
}

#[cfg(test)]
mod tests {
    use mugen_characters::AttackProfile;

    use super::*;

    #[test]
    fn a_correction_moves_an_eighth_and_stays_within_bounds() {
        let mut values = ActionValues::default();
        let context = TacticalContext::from_index(1);
        values.learn(context, 3, 100, 180);
        assert_eq!(values.correction(context, 3), 0, "one outcome isn't used yet");
        for _ in 0..40 {
            values.learn(context, 3, 100, 180);
        }
        // Always off by 80: the correction gets there, less what whole numbers drop, and
        // expectations corrected by it miss by next to nothing.
        let used = values.correction(context, 3);
        assert!((50..=80).contains(&used), "{used}");
        for _ in 0..200 {
            values.learn(context, 3, 0, -2_000);
        }
        // It only goes so far, which leaves expectations still off: a part of it is used.
        let used = values.correction(context, 3);
        assert!((-MOST_CORRECTION..-100).contains(&used), "{used}");
        assert_eq!(values.correction(context, 4), 0, "another kind learned nothing");
        assert_eq!(values.correction(TacticalContext::from_index(2), 3), 0);
    }

    #[test]
    fn a_correction_that_only_follows_luck_is_left_out() {
        let mut values = ActionValues::default();
        let context = TacticalContext::from_index(0);
        // Off by as much one way as the other, turn about: nothing to correct.
        for turn in 0..40 {
            let actual = if turn % 2 == 0 { 400 } else { -400 };
            values.learn(context, 2, 0, actual);
        }
        assert_eq!(values.correction(context, 2), 0);
    }

    #[test]
    fn a_move_that_never_enters_stops_being_trusted_down_to_an_eighth() {
        let mut experiences = MoveExperiences::default();
        assert_eq!(experiences.of(5).acceptance(), SURE);
        experiences.tried(5, false);
        assert_eq!(experiences.of(5).acceptance(), SURE * 3 / 4, "a quarter less");
        for _ in 0..20 {
            experiences.tried(5, false);
        }
        assert_eq!(experiences.of(5).acceptance(), LEAST_COMING_OUT);
        experiences.tried(5, true);
        let back = LEAST_COMING_OUT + (SURE - LEAST_COMING_OUT) / 4;
        assert_eq!(experiences.of(5).acceptance(), back, "a quarter of the way to sure");
        assert_eq!(experiences.of(6).attempted, 0, "another move is untouched");
    }

    /// The power a bar of three levels holds.
    const THREE_LEVELS: i32 = 3 * POWER_LEVEL;

    /// A hyper attack, as its files would give one.
    fn hyper() -> AttackProfile {
        AttackProfile {
            state: 3000,
            kind: mugen_characters::AttackKind::Strike,
            level: AttackLevel::Hyper,
            startup: 10,
            active: 4,
            duration: 60,
            reach: mugen_characters::Extent::default(),
            farthest_front: 0,
            ends_forward: 0,
            projectile_speed: 0,
            damage: 200,
            guard_damage: 20,
            guarded_by: Default::default(),
            hits: Default::default(),
            knocks_down: true,
            known: Default::default(),
            length_varies: false,
        }
    }

    #[test]
    fn a_move_whose_power_was_not_read_is_not_pressed_twice_at_one_level_after_leading_nowhere() {
        let mut experiences = MoveExperiences::default();
        assert!(experiences.power_allows(4, 0, 0), "nothing was shown yet");
        experiences.tried_with_power(4, false, 0);
        assert!(
            !experiences.power_allows(4, 0, 0),
            "not again at the level it led nowhere at"
        );
        assert!(experiences.power_allows(4, 1, 0), "the next level shown tries it again");
        experiences.tried_with_power(4, false, 1);
        assert!(!experiences.power_allows(4, 1, 0));
        assert!(!experiences.power_allows(4, 0, 0), "nor at a level below");
        assert!(experiences.power_allows(4, 2, 0));
        assert!(experiences.power_allows(5, 0, 0), "another move is untouched");
    }

    #[test]
    fn a_press_of_a_move_whose_power_was_not_read_counts_for_its_coming_out_either_way() {
        let mut experiences = MoveExperiences::default();
        experiences.tried_with_power(4, false, 0);
        let after_one = experiences.of(4).acceptance();
        assert_eq!(after_one, SURE * 3 / 4, "why it led nowhere isn't known: it counts");
        experiences.tried_with_power(4, true, 1);
        assert!(experiences.of(4).acceptance() > after_one);
        // Leading nowhere at a level it came out at counts as any press does.
        let before = experiences.of(4).acceptance();
        experiences.tried_with_power(4, false, 1);
        assert!(experiences.of(4).acceptance() < before);
        assert_eq!(experiences.of(4).attempted, 3);
    }

    #[test]
    fn a_move_whose_power_was_not_read_stays_tried_at_a_level_it_came_out_at() {
        let mut experiences = MoveExperiences::default();
        experiences.tried_with_power(4, false, 0);
        experiences.tried_with_power(4, true, 1);
        // The power was spent, and is back at the same level: tried again there and above,
        // and not where it led nowhere.
        assert!(experiences.power_allows(4, 1, 0));
        assert!(experiences.power_allows(4, 3, 0));
        assert!(!experiences.power_allows(4, 0, 0));
        // Leading nowhere at that level again doesn't put it off there.
        experiences.tried_with_power(4, false, 1);
        assert!(experiences.power_allows(4, 1, 0));
        // A level never led nowhere at, below one it came out at, is as before anything showed.
        let mut experiences = MoveExperiences::default();
        experiences.tried_with_power(6, true, 2);
        assert!(experiences.power_allows(6, 1, 0));
        assert!(!experiences.power_allows(6, 1, 2));
        assert!(experiences.power_allows(6, 2, 3), "it came out there");
    }

    #[test]
    fn a_hyper_attack_whose_power_was_not_read_waits_for_one_level_before_it_is_first_tried() {
        let hyper = hyper();
        let plain = AttackProfile {
            level: AttackLevel::Special,
            ..hyper
        };
        let first_try = levels_before_first_try(Some(&hyper), true, THREE_LEVELS);
        let experiences = MoveExperiences::default();
        assert!(!experiences.power_allows(4, level_shown(POWER_LEVEL - 1), first_try));
        assert!(experiences.power_allows(4, level_shown(POWER_LEVEL), first_try));
        assert_eq!(levels_before_first_try(Some(&plain), true, THREE_LEVELS), 0);
        assert_eq!(
            levels_before_first_try(None, true, THREE_LEVELS),
            0,
            "a move that hits nothing"
        );
        assert_eq!(
            levels_before_first_try(Some(&hyper), true, POWER_LEVEL - 1),
            0,
            "a bar that can't hold a level waits for nothing"
        );
        assert_eq!(
            levels_before_first_try(Some(&hyper), false, THREE_LEVELS),
            0,
            "only what its state adds or sets couldn't be read: power it may gain once in it"
        );
    }

    #[test]
    fn what_a_move_took_is_remembered() {
        let mut experiences = MoveExperiences::default();
        experiences.finished(9, 80, true);
        assert_eq!(experiences.of(9).damage, 80);
        experiences.finished(9, 160, true);
        assert_eq!(experiences.of(9).damage, 90);
        experiences.finished(9, 0, true);
        assert_eq!(experiences.of(9).guarded, 1);
    }

    #[test]
    fn a_move_that_keeps_coming_to_less_is_expected_to_come_to_less_from_the_first_time() {
        let mut experiences = MoveExperiences::default();
        experiences.came_to(4, -1_500);
        assert_eq!(experiences.of(4).correction(), -375, "a quarter of the way at once");
        for _ in 0..20 {
            experiences.came_to(4, -1_500);
        }
        let learned = experiences.of(4).correction();
        assert!((-1_500..-1_400).contains(&learned), "{learned}");
        assert_eq!(experiences.of(5).correction(), 0, "another move is untouched");
        for _ in 0..40 {
            experiences.came_to(4, -3 * MOST_MOVE_CORRECTION);
        }
        assert_eq!(experiences.of(4).correction(), -MOST_MOVE_CORRECTION);
    }

    #[test]
    fn what_a_move_came_to_by_luck_corrects_it_little() {
        let mut experiences = MoveExperiences::default();
        for turn in 0..40 {
            let off_by = if turn % 2 == 0 { 600 } else { -600 };
            experiences.came_to(7, off_by);
        }
        // Off by as much one way as the other: what is left is the last outcome's echo.
        assert!(
            experiences.of(7).correction().abs() <= 100,
            "{}",
            experiences.of(7).correction()
        );
    }

    /// Everything kept, place by place, as it is folded.
    fn folded(experiences: &MoveExperiences) -> Vec<u32> {
        let mut values = Vec::new();
        experiences.fold(|value| values.push(value));
        values
    }

    /// One turn of the move at `index`: its buttons pressed at `level` of the bar, which led to
    /// it or didn't, and when they did, what it took and what it came to.
    fn one_turn(experiences: &mut MoveExperiences, index: u16, turn: i32) {
        let accepted = turn % 3 != 0;
        experiences.tried_with_power(index, accepted, (turn % 4) as u8);
        if accepted {
            experiences.finished(index, 40 + turn, turn % 2 == 0);
            experiences.came_to(index, 300 - 50 * turn);
        }
    }

    /// Every place held, each move pressed twice but the one at `least_tried`, pressed once, at
    /// the second level of the bar, for nothing.
    fn every_place_held(least_tried: u16) -> MoveExperiences {
        let mut experiences = MoveExperiences::default();
        for index in 0..MOVES_REMEMBERED as u16 {
            if index == least_tried {
                experiences.tried_with_power(index, false, 2);
                continue;
            }
            experiences.tried(index, true);
            experiences.tried(index, false);
            experiences.finished(index, 10 + index as i32, true);
        }
        experiences
    }

    #[test]
    fn two_moves_whose_search_starts_at_one_place_keep_all_that_is_known_of_each() {
        let one = 4;
        let other = one + MOVES_REMEMBERED as u16;
        let mut both = MoveExperiences::default();
        let (mut one_alone, mut other_alone) = (MoveExperiences::default(), MoveExperiences::default());
        for turn in 0..30 {
            one_turn(&mut both, one, turn);
            one_turn(&mut both, other, turn + 1);
            one_turn(&mut one_alone, one, turn);
            one_turn(&mut other_alone, other, turn + 1);
        }
        for (index, alone) in [(one, &one_alone), (other, &other_alone)] {
            assert_eq!(both.of(index), alone.of(index), "move {index}");
            assert_eq!(both.came_out_at(index), alone.came_out_at(index), "move {index}");
            for level in 0..=MOST_LEVELS_TOLD {
                assert_eq!(
                    both.power_allows(index, level, 0),
                    alone.power_allows(index, level, 0),
                    "move {index} at level {level}"
                );
            }
        }
        assert!(both.of(one).attempted > 0 && both.of(one).correction() != 0);
    }

    #[test]
    fn with_every_place_held_a_new_move_takes_the_place_of_the_move_pressed_least() {
        let least_tried = 30;
        let mut experiences = every_place_held(least_tried);
        assert!(
            !experiences.power_allows(least_tried, 2, 0),
            "it led nowhere at that level"
        );
        let before = experiences;
        // A move whose search starts at another move's place, pressed for the first time.
        let newcomer = 10 + MOVES_REMEMBERED as u16;
        experiences.tried_with_power(newcomer, true, 1);
        assert_eq!(experiences.of(newcomer).attempted, 1);
        assert_eq!(experiences.came_out_at(newcomer), Some(1));
        assert_eq!(experiences.of(least_tried), MoveExperience::default(), "given up");
        assert_eq!(experiences.came_out_at(least_tried), None);
        assert!(
            experiences.power_allows(least_tried, 2, 0),
            "its power record went with it"
        );
        for index in (0..MOVES_REMEMBERED as u16).filter(|&index| index != least_tried) {
            assert_eq!(experiences.of(index), before.of(index), "move {index} is intact");
            assert_eq!(experiences.came_out_at(index), before.came_out_at(index));
        }
        // The move given up, pressed again, takes the place of the move now pressed least: the
        // one just placed, which was pressed once, as it was.
        experiences.tried(least_tried, true);
        assert_eq!(experiences.of(least_tried).attempted, 1);
        assert_eq!(experiences.of(newcomer), MoveExperience::default());
        assert_eq!(experiences.of(10), before.of(10));
    }

    #[test]
    fn an_outcome_that_comes_after_its_move_was_given_up_changes_nothing() {
        let least_tried = 10;
        let mut experiences = every_place_held(least_tried);
        // The move pressed least was set about, and before what it came to was known, a move
        // whose search starts at its place was pressed and took its place.
        let newcomer = least_tried + MOVES_REMEMBERED as u16;
        experiences.tried(newcomer, false);
        let before = experiences;
        experiences.finished(least_tried, 300, true);
        experiences.came_to(least_tried, -2_000);
        assert_eq!(experiences, before);
        assert_eq!(folded(&experiences), folded(&before));
        assert_eq!(experiences.of(newcomer).attempted, 1);
        assert_eq!(experiences.of(newcomer).damage, 0);
        assert_eq!(experiences.of(least_tried), MoveExperience::default());
    }

    #[test]
    fn an_outcome_of_a_move_never_pressed_takes_a_free_place_as_a_press_does() {
        let mut experiences = MoveExperiences::default();
        // Two moves whose search starts at one place: the second takes the next free one.
        let (one, other) = (70, 70 - MOVES_REMEMBERED as u16);
        experiences.finished(one, 120, true);
        experiences.came_to(other, -800);
        assert_eq!(experiences.of(one).damage, 120);
        assert_eq!(experiences.of(other).correction(), -200);
        assert_eq!(experiences.of(other).attempted, 0);
        assert_eq!(experiences.of(one + MOVES_REMEMBERED as u16), MoveExperience::default());
    }

    #[test]
    fn a_catalog_no_longer_than_the_places_keeps_each_move_in_the_place_of_its_index() {
        let mut experiences = MoveExperiences::default();
        let mut alone = [MoveExperiences::default(); 4];
        // Moves met in another order than their places', each with turns of its own.
        let order: [u16; 4] = [63, 0, 41, 7];
        for turn in 0..12 {
            for (which, &index) in order.iter().enumerate() {
                one_turn(&mut experiences, index, turn + which as i32);
                one_turn(&mut alone[which], index, turn + which as i32);
            }
        }
        for (which, &index) in order.iter().enumerate() {
            assert_eq!(
                experiences.moves[index as usize],
                alone[which].of(index),
                "move {index}"
            );
            assert_eq!(
                experiences.power_levels[index as usize],
                alone[which].power_levels[index as usize]
            );
        }
        // Folded place by place, so by index: what was folded before places were searched.
        let mut by_index = Vec::new();
        for index in [0, 7, 41, 63] {
            let which = order.iter().position(|&each| each == index).unwrap_or_default();
            by_index.extend(folded(&alone[which]));
        }
        assert_eq!(folded(&experiences), by_index);
    }
}
