//! [`OpponentHabits`]: what the opponent was seen to begin in this fight, situation by
//! situation, and what that makes of the shares known beforehand.
//!
//! The shares a decision weighs with say how likely each [`Commitment`] is in a window of
//! ticks. Before anything is seen they are what fighting games are generally like
//! ([`TacticalContext::known_beforehand`]). An opponent has habits of its own: one that never
//! fires isn't about to, and one that only goes low goes low. So each window the opponent is
//! seen free and beginning nothing is counted, and each thing it is seen to begin, by the
//! situation it began in, and again over all situations together. A situation's shares are
//! what was watched there added to how this opponent plays over all of them, counted as so
//! many windows watched; and that is what was watched over all situations added to the shares
//! known beforehand, counted the same way: the estimate of a share from counts and a prior, as
//! in fictitious play[^fictitious], with the prior of each situation pooled from the opponent's
//! own play[^pooled]. A situation that has seen little goes by how this opponent plays
//! elsewhere, and its own counts soon take over. Each new count takes a part off the older ones,
//! so that an opponent that changes what it does is followed.
//!
//! Only what the situation itself rules out is left out of its shares: a commitment the
//! opponent's character has no move for, or one that a situation never sees before anything
//! is learned, as a throw from afar. "Nothing" and guarding are commitments like the others,
//! and keep what they are counted.
//!
//! All of it comes from the opponent as it is read late, like every sight of it: what it
//! pressed, and what it meant, nobody is told.
//!
//! The habits are one plain value, with the character they were learned about, and nothing
//! else of a computer player is in it: it can be read out of one player
//! ([`ComputerPlayer::opponent_habits`](crate::ComputerPlayer::opponent_habits)) and handed to
//! another before its first tick
//! ([`ComputerPlayer::knowing_opponent_habits`](crate::ComputerPlayer::knowing_opponent_habits)),
//! as when someone keeps a character from one fight to the next. Fading goes by counts and
//! not by the ticks of a fight, so habits handed on simply go on fading.
//!
//! [^fictitious]: G. W. Brown, "Iterative solution of games by fictitious play", in Activity
//!     Analysis of Production and Allocation, Wiley, 1951; D. Fudenberg and D. K. Levine, The
//!     Theory of Learning in Games, MIT Press, 1998, chapter 2.
//! [^pooled]: A. Gelman et al., Bayesian Data Analysis, 3rd edition, CRC Press, 2013, chapter 5:
//!     estimates for many small groups each drawn toward what the groups show together.

use mugen_expressions::{MoveType, StateType};

use crate::commitment::{is_guarding, Distribution, CERTAIN};
use crate::exchange::WINDOW;
use crate::{BodySight, Commitment, Divisor, TacticalContext};

/// What one window watched, or one thing seen to begin, adds to a count: counts are kept in
/// 256ths, so that fading takes something off a small one too.
const ONE_SEEN: i32 = 256;
/// How many windows watched the shares known beforehand count as beside what was watched over
/// all situations: where what is learned weighs whole, one window of an opponent seen free and
/// beginning nothing is believed as much as all that was known. Measured.
const KNOWN_BEFOREHAND_WINDOWS: i32 = 1;
/// How many windows watched how the opponent plays over all situations counts as in one
/// situation: two windows watched there weigh as much as all of its play elsewhere. A starting
/// policy, small so that a situation's own counts take over quickly.
const POOLED_WINDOWS: i32 = 2;
/// A share known beforehand no greater than this is of a commitment the situation rules out:
/// every share known beforehand is at least this, to be divided by.
const RULED_OUT_SHARE: u16 = 1;
/// Each new count in a situation takes one part in this many off the counts before it there:
/// what was seen that many counts ago weighs about a third of what is seen now. Measured.
const FADES_ONE_PART_IN: i32 = 32;
/// All of what was learned, in a hundred.
const WHOLE_INFLUENCE: i32 = 100;

/// What an opponent was seen to begin, situation by situation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OpponentHabits {
    /// The digest of the catalog of the character these were learned about.
    digest: u64,
    /// How often it was seen to begin each commitment in each situation, in [`ONE_SEEN`]ths,
    /// the older counts faded.
    begun: [[u16; Commitment::COUNT]; TacticalContext::COUNT],
    /// How often it was seen to begin each commitment over all situations, counted and faded
    /// on their own as each count comes, in the same units: not added up from `begun`, whose
    /// counts fade only as their own situation is counted.
    overall: [u16; Commitment::COUNT],
    /// For how many ticks it was seen free and beginning nothing in each situation, since
    /// the last count there.
    free_ticks: [u8; TacticalContext::COUNT],
}

impl Default for OpponentHabits {
    /// Nothing seen, of nobody.
    fn default() -> Self {
        Self::of_character(0)
    }
}

impl OpponentHabits {
    /// Nothing seen yet of an opponent whose character's catalog has `digest`.
    pub const fn of_character(digest: u64) -> Self {
        Self {
            digest,
            begun: [[0; Commitment::COUNT]; TacticalContext::COUNT],
            overall: [0; Commitment::COUNT],
            free_ticks: [0; TacticalContext::COUNT],
        }
    }

    /// The digest of the catalog of the character these were learned about: habits of one
    /// character say nothing of someone who plays another.
    pub const fn digest(&self) -> u64 {
        self.digest
    }

    /// How often it was seen to begin each commitment in each situation, in 256ths of a
    /// time, the older ones faded: by [`TacticalContext::index`], then by
    /// [`Commitment::index`]. For whoever keeps a record of what was learned.
    pub const fn seen_to_begin(&self) -> &[[u16; Commitment::COUNT]; TacticalContext::COUNT] {
        &self.begun
    }

    /// How often it was seen to begin each commitment over all situations, in 256ths of a
    /// time, the older ones faded: by [`Commitment::index`].
    pub const fn seen_to_begin_overall(&self) -> &[u16; Commitment::COUNT] {
        &self.overall
    }

    /// Takes in the opponent as it was seen on a tick of a round being fought: `seen` is how
    /// it looked, `begun` what it began on that tick, `context` the situation the player was
    /// in on it, and `stays_up` whether it stays up in the air, where it is as free to begin
    /// something as on its feet. Says whether the counts changed: the shares of every situation are then
    /// to be got ready again, as each borrows from all.
    pub fn watch(
        &mut self,
        context: TacticalContext,
        seen: &BodySight,
        begun: Option<Commitment>,
        stays_up: bool,
    ) -> bool {
        let index = context.index();
        match begun {
            Some(commitment) => {
                self.free_ticks[index] = 0;
                self.count(index, commitment);
            }
            None if is_free(seen, stays_up) => {
                self.free_ticks[index] += 1;
                if (self.free_ticks[index] as i32) < WINDOW {
                    return false;
                }
                self.free_ticks[index] = 0;
                self.count(index, Commitment::Nothing);
            }
            // In the middle of something, or helpless: it could begin nothing.
            None => return false,
        }
        true
    }

    /// One more of `commitment` in the situation at `index` and over all, and a part off what
    /// was counted in each before.
    fn count(&mut self, index: usize, commitment: Commitment) {
        for counts in [&mut self.begun[index], &mut self.overall] {
            for count in counts.iter_mut() {
                // Rounded up, so that a count nothing adds to fades to nothing.
                *count -= count.div_ceil(FADES_ONE_PART_IN as u16);
            }
            counts[commitment.index()] += ONE_SEEN as u16;
        }
    }

    /// How likely each commitment is taken to be in `context`: what was seen there, added to
    /// how the opponent plays over all situations counted as [`POOLED_WINDOWS`] windows; and
    /// that is what was seen over all situations, added to `known_beforehand` counted as
    /// [`KNOWN_BEFOREHAND_WINDOWS`]. What `known_beforehand` rules out stays out. `influence`
    /// is how much what was learned weighs at the player's level, in a hundred.
    pub fn expected(&self, context: TacticalContext, known_beforehand: &Distribution, influence: i32) -> Distribution {
        let open = |index: usize| known_beforehand[index] > RULED_OUT_SHARE;
        let weighed = |counts: &[u16; Commitment::COUNT], index: usize| {
            if open(index) {
                counts[index] as i32 * influence / WHOLE_INFLUENCE
            } else {
                0
            }
        };
        let counts = &self.begun[context.index()];
        let sum =
            |counts: &[u16; Commitment::COUNT]| (0..Commitment::COUNT).map(|index| weighed(counts, index)).sum::<i32>();
        let (watched_here, watched_overall) = (sum(counts), sum(&self.overall));
        if watched_overall == 0 {
            return *known_beforehand;
        }
        // In ONE_SEEN-ths of a window: what was known counts as so many windows, how the
        // opponent plays over all situations as so many more, and what was watched as the
        // windows it was. Every share of one step is divided by the same number, got ready
        // once.
        let known = KNOWN_BEFOREHAND_WINDOWS * ONE_SEEN;
        let pooled = POOLED_WINDOWS * ONE_SEEN;
        let overall_whole = Divisor::of(known + watched_overall);
        let here_whole = Divisor::of(pooled + watched_here);
        let mut expected = [0u16; Commitment::COUNT];
        for (index, share) in expected.iter_mut().enumerate() {
            if !open(index) {
                *share = known_beforehand[index];
                continue;
            }
            let rate = overall_whole
                .divide(known_beforehand[index] as i32 * known + weighed(&self.overall, index) * CERTAIN as i32);
            let moved = here_whole.divide(rate * pooled + weighed(counts, index) * CERTAIN as i32);
            // No share is ever nothing at all, as none is beforehand.
            *share = moved.max(1) as u16;
        }
        expected
    }

    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(self.digest as u32);
        fold((self.digest >> u32::BITS) as u32);
        for pair in self.overall.chunks(2) {
            fold((pair[0] as u32) << 16 | pair.get(1).copied().unwrap_or(0) as u32);
        }
        for (counts, free_ticks) in self.begun.iter().zip(self.free_ticks) {
            for pair in counts.chunks(2) {
                fold((pair[0] as u32) << 16 | pair.get(1).copied().unwrap_or(0) as u32);
            }
            fold(free_ticks as u32);
        }
    }
}

/// Whether a body seen like `body` could begin something: on its feet, or up in the air where
/// it `stays_up`, in its own states, and neither attacking, guarding nor being hit.
fn is_free(body: &BodySight, stays_up: bool) -> bool {
    let on_its_feet = matches!(body.state_type, StateType::Standing | StateType::Crouching);
    let placed = on_its_feet || (stays_up && body.state_type == StateType::Air);
    body.in_own_states && placed && body.move_type == MoveType::Idle && !is_guarding(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn far() -> TacticalContext {
        TacticalContext::new(false, false, false)
    }

    fn near() -> TacticalContext {
        TacticalContext::new(true, false, false)
    }

    fn known(context: TacticalContext) -> Distribution {
        context.known_beforehand(&[true; Commitment::COUNT])
    }

    fn share(habits: &OpponentHabits, context: TacticalContext, commitment: Commitment) -> i32 {
        habits.expected(context, &known(context), WHOLE_INFLUENCE)[commitment.index()] as i32
    }

    /// Watches an opponent that stands free for `ticks` of a fought round, in `context`.
    /// Says how many times a count changed.
    fn watch_idle(habits: &mut OpponentHabits, context: TacticalContext, ticks: i32) -> i32 {
        (0..ticks)
            .map(|_| habits.watch(context, &BodySight::default(), None, false) as i32)
            .sum()
    }

    /// Watches an opponent begin `commitment` in `context`, `times` over.
    fn watch_begin(habits: &mut OpponentHabits, context: TacticalContext, commitment: Commitment, times: i32) {
        for _ in 0..times {
            assert!(habits.watch(context, &BodySight::default(), Some(commitment), false));
        }
    }

    #[test]
    fn with_nothing_seen_the_shares_are_those_known_beforehand() {
        let habits = OpponentHabits::default();
        for index in 0..TacticalContext::COUNT {
            let context = TacticalContext::from_index(index);
            assert_eq!(
                habits.expected(context, &known(context), WHOLE_INFLUENCE),
                known(context)
            );
        }
    }

    #[test]
    fn an_opponent_that_keeps_doing_nothing_is_expected_to_do_nothing() {
        let mut habits = OpponentHabits::default();
        let before = known(far());
        let windows = 5 * KNOWN_BEFOREHAND_WINDOWS;
        let counted = watch_idle(&mut habits, far(), windows * WINDOW);
        assert_eq!(counted, windows, "one count a window watched");
        let nothing = share(&habits, far(), Commitment::Nothing);
        let ranged = share(&habits, far(), Commitment::Ranged);
        assert!(nothing > before[Commitment::Nothing.index()] as i32);
        // Five times as many windows of nothing as the shares known beforehand count as: over
        // all situations, what was expected to be fired is about a sixth of what it was, a
        // little more for the fading. Here, where all of those windows were, the five weigh
        // beside that as five windows do beside two: what is expected to be fired is less
        // again, about a third of that.
        let ranged_before = before[Commitment::Ranged.index()] as i32;
        let rate = ranged_before * KNOWN_BEFOREHAND_WINDOWS / (windows + KNOWN_BEFOREHAND_WINDOWS);
        let expected = rate * POOLED_WINDOWS / (windows + POOLED_WINDOWS);
        assert!(
            (expected..=expected * 3 / 2).contains(&ranged),
            "{ranged} of {ranged_before}: {expected} expected"
        );
        // A situation where nothing was watched goes by how the opponent plays overall.
        let near_nothing = share(&habits, near(), Commitment::Nothing);
        assert!(
            near_nothing > known(near())[Commitment::Nothing.index()] as i32,
            "{near_nothing}"
        );
        assert!(near_nothing < nothing, "but not as surely as where it was watched");
    }

    #[test]
    fn a_situation_with_nothing_of_its_own_borrows_and_its_own_counts_soon_take_over() {
        let mut habits = OpponentHabits::default();
        // Far away it fires, window after window.
        watch_begin(&mut habits, far(), Commitment::Ranged, 12);
        let borrowed = share(&habits, near(), Commitment::Ranged);
        let known_near = known(near())[Commitment::Ranged.index()] as i32;
        assert!(borrowed > 8 * known_near, "{borrowed} of {known_near}: it fires");
        // Up close it goes low: after a few of its own, up close is about going low.
        watch_begin(&mut habits, near(), Commitment::Low, 4);
        let low = share(&habits, near(), Commitment::Low);
        let ranged = share(&habits, near(), Commitment::Ranged);
        assert!(low > CERTAIN as i32 / 2, "{low}");
        assert!(low > 2 * ranged, "{low} against {ranged}");
    }

    #[test]
    fn nothing_keeps_its_share_and_what_a_situation_rules_out_stays_out() {
        let mut habits = OpponentHabits::default();
        // It throws up close, and does nothing afar.
        watch_begin(&mut habits, near(), Commitment::Throw, 10);
        watch_idle(&mut habits, far(), 10 * WINDOW);
        let nothing = share(&habits, far(), Commitment::Nothing);
        assert!(nothing > CERTAIN as i32 * 3 / 4, "{nothing}");
        // No throw is expected from afar, however often it throws up close.
        assert_eq!(
            share(&habits, far(), Commitment::Throw),
            known(far())[Commitment::Throw.index()] as i32
        );
        let shares = habits.expected(far(), &known(far()), WHOLE_INFLUENCE);
        let total: i32 = shares.iter().map(|share| *share as i32).sum();
        assert!(
            (CERTAIN as i32 - Commitment::COUNT as i32..=CERTAIN as i32 + Commitment::COUNT as i32).contains(&total),
            "{total}: the shares make the whole"
        );
    }

    #[test]
    fn what_is_begun_is_counted_in_the_situation_it_began_in() {
        let mut habits = OpponentHabits::default();
        assert!(habits.watch(far(), &BodySight::default(), Some(Commitment::Low), false));
        let far_low = share(&habits, far(), Commitment::Low) - known(far())[Commitment::Low.index()] as i32;
        let near_low = share(&habits, near(), Commitment::Low) - known(near())[Commitment::Low.index()] as i32;
        assert!(far_low > 0 && near_low > 0, "{far_low} {near_low}");
        assert!(far_low > near_low, "where it began weighs most: {far_low} {near_low}");
    }

    #[test]
    fn an_opponent_that_changes_what_it_does_is_followed() {
        let mut habits = OpponentHabits::default();
        watch_begin(&mut habits, near(), Commitment::Jump, 200);
        let jump = share(&habits, near(), Commitment::Jump);
        let low = share(&habits, near(), Commitment::Low);
        assert!(
            jump > CERTAIN as i32 * 3 / 4 && low < CERTAIN as i32 / 20,
            "{jump} {low}"
        );
        // It goes low from now on: a low is the likelier once it has gone low about as many
        // times as it takes what was seen before to fade to half.
        let mut lows = 0;
        while share(&habits, near(), Commitment::Low) <= share(&habits, near(), Commitment::Jump) {
            watch_begin(&mut habits, near(), Commitment::Low, 1);
            lows += 1;
        }
        let half_life = FADES_ONE_PART_IN * 7 / 10;
        assert!((half_life - 4..=half_life + 4).contains(&lows), "{lows} lows");
        // And what it did before fades to nothing.
        watch_begin(&mut habits, near(), Commitment::Low, 600);
        assert_eq!(habits.begun[near().index()][Commitment::Jump.index()], 0);
    }

    #[test]
    fn counts_stay_within_what_a_cell_holds_however_long_the_fight() {
        let mut habits = OpponentHabits::default();
        watch_begin(&mut habits, near(), Commitment::Strike, 5_000);
        let count = habits.begun[near().index()][Commitment::Strike.index()] as i32;
        assert!(count <= FADES_ONE_PART_IN * ONE_SEEN, "{count}");
        assert!(count > (FADES_ONE_PART_IN - 1) * ONE_SEEN, "{count}");
    }

    #[test]
    fn an_opponent_in_the_middle_of_something_is_not_doing_nothing() {
        let mut habits = OpponentHabits::default();
        let attacking = BodySight {
            move_type: MoveType::Attack,
            ..BodySight::default()
        };
        let in_the_air = BodySight {
            state_type: StateType::Air,
            ..BodySight::default()
        };
        for body in [attacking, in_the_air] {
            for _ in 0..10 * WINDOW {
                assert!(!habits.watch(far(), &body, None, false));
            }
        }
        assert_eq!(habits, OpponentHabits::default());
        // One that stays up there is free up there.
        let staying_up = 3;
        for _ in 0..staying_up * WINDOW {
            habits.watch(far(), &in_the_air, None, true);
        }
        assert_eq!(
            habits.seen_to_begin()[far().index()][Commitment::Nothing.index()] as i32,
            (1..=staying_up).fold(0u16, |count, _| count - count.div_ceil(FADES_ONE_PART_IN as u16)
                + ONE_SEEN as u16) as i32
        );
    }

    #[test]
    fn what_was_learned_weighs_as_much_as_the_level_says() {
        let mut habits = OpponentHabits::default();
        watch_begin(&mut habits, near(), Commitment::Low, 8);
        let known = known(near());
        let low = |influence: i32| habits.expected(near(), &known, influence)[Commitment::Low.index()];
        assert_eq!(low(0), known[Commitment::Low.index()]);
        assert!(low(10) > low(0));
        assert!(low(35) > low(10));
        assert!(low(WHOLE_INFLUENCE) > low(35));
    }

    #[test]
    fn habits_keep_the_character_they_were_learned_about() {
        let mut habits = OpponentHabits::of_character(0x51ab);
        watch_begin(&mut habits, near(), Commitment::Low, 3);
        assert_eq!(habits.digest(), 0x51ab);
        assert_ne!(habits, OpponentHabits::of_character(0x51ab));
    }
}
