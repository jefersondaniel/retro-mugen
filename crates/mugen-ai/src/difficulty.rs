//! [`Difficulty`]: what each of the eight levels changes in how the computer plays.
//!
//! A level never changes life, damage, power or physics, and never lets the computer see more.
//! It changes how late the computer sees its opponent, how often and how widely it thinks, how
//! often it picks its best idea, how reliably its hands enter a motion, how often it sets about
//! an attack and thinks of defending, how much it trusts what it learned, how long a string
//! it cancels, how often and how soon it gets back on its feet out of a fall, and how often it
//! comes out of being hit or knocked down with something already in mind. And how soon it can
//! choose anything because of what happened to its own body without its buttons asking for it
//! ([`OwnEvents`](crate::OwnEvents)).
//!
//! Two kinds of number are in a level, and they answer to two kinds of opponent.
//! How often it decides and how far ahead it looks carry the ladder of one level against
//! another, computer against computer. To someone who plays as people do, pressing the moment
//! they can, from a little too far, guarding little, those numbers are nothing: with them
//! alone every level from the first to the eighth beat such a player in every match. What a
//! person feels is what a level has in its hands and how busy it is: how often a motion comes
//! out, how often it sets about an attack when it could, how often defending occurs to it
//! ([`Willingness`](crate::Willingness)). Those three carry the levels below the seventh, and
//! were set against a scripted opponent given the numbers of matches a person played.

/// The easiest level: the fight's easiest `AILevel`.
pub const LOWEST_LEVEL: i32 = mugen_fight::LOWEST_AI_LEVEL;
/// The hardest level.
pub const HIGHEST_LEVEL: i32 = mugen_fight::HIGHEST_AI_LEVEL;

/// The numbers of one level. They are versioned together with
/// [`POLICY_VERSION`](crate::POLICY_VERSION): changing any is a new policy.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Difficulty {
    pub level: u8,
    /// How many ticks late the computer sees its opponent.
    pub observation_delay: u8,
    /// How many ticks after something happened to its own body that its buttons didn't ask
    /// for, its move touching, being hit, a hit reaching it while it can do nothing, what
    /// that tells is first there for a choice to be made or changed by
    /// ([`OwnEvents`](crate::OwnEvents)). Every level starts with the ticks it sees its
    /// opponent late by. That is where this policy starts and not a figure measured of
    /// people: it is a number of its own so that the two can be set apart.
    pub own_event_delay: u8,
    /// How many ticks a plain action is held before the next decision: walking, waiting or
    /// guarding, it answers nothing sooner.
    pub decision_interval: u8,
    /// How many candidates a decision weighs.
    pub shortlist: u8,
    /// How many ticks ahead a decision looks: what takes longer to reach the opponent isn't
    /// counted on.
    pub horizon: u8,
    /// How many steps a plan has: 1 acts from where its player is, 2 can jump in or enter one
    /// of its character's modes first.
    pub plan_steps: u8,
    /// How often, in a hundred, it picks the candidate that scored best.
    pub best_choice_percent: u8,
    /// How often, in a hundred, its hands enter a motion right.
    pub recipe_success_percent: u8,
    /// For how many spells in a hundred it sets about an attack when one is worth it: for the
    /// others it gets about, waits or defends, as someone does who isn't sure what to press.
    pub attack_percent: u8,
    /// For how many spells in a hundred defending occurs to it: guarding, or getting out of
    /// the way by a jump.
    pub defence_percent: u8,
    /// The most what it learned weighs against what it knew, in a hundred.
    pub learned_influence_percent: u8,
    /// How many moves it follows a move with: said beforehand with the plan, as a string,
    /// or chosen one by one once it could know that the move before touched.
    pub cancels: u8,
    /// How much worse than the best a candidate picked instead can score.
    pub most_score_loss: i16,
    /// Of a hundred falls its character has a way out of, in how many it presses for it
    /// ([`FallRecovery`](crate::FallRecovery)).
    pub recovery_percent: u8,
    /// How many ticks into such a fall it starts pressing at the soonest. A fall adds as
    /// many again at most, drawn for it, so no level presses on the same tick every time.
    /// And never before what led to the fall is there to choose by: `own_event_delay` ticks
    /// after the first hit of the spell it fell in.
    pub recovery_delay: u8,
    /// Of a hundred times it can do nothing for a while, hit, guarding a hit, knocked down
    /// or thrown, in how many it has chosen what to do by the time control comes back, and
    /// does it at once. In the others it comes back with nothing in mind, and decides then
    /// as it does at any other time. A spell shorter than `own_event_delay` leaves no level
    /// the time to choose anything: it is over before what began it is there to choose by.
    pub wake_up_percent: u8,
    /// How many sightings of a move its enemy was watched making, each agreeing with the
    /// others and showing whole what a reckoning goes by, it takes for what was watched to
    /// stand for the move in place of what its character's files say. Recognising a move as
    /// an attack takes no more than one. A starting policy, waiting on the levels' final
    /// calibration: twice the least at the top, where one sighting is a possible variant and
    /// two that agree are the move, and twice that at the bottom.
    pub watched_sightings_needed: u8,
    /// Whether a take-off's landing is priced at the take-off, and
    /// what its landings came to is learned. Not at the easiest level, which they made harder to beat.
    pub weighs_landings: bool,
}

/// The easiest level that prices and learns its landings.
const LOWEST_LEVEL_WEIGHING_LANDINGS: u8 = 2;

/// One level, written as a row: the level; how late it sees, which is also how late what
/// happens to its own body is there to choose by, and how often it decides, in ticks; how many candidates it weighs, how many ticks ahead and in how many steps; how often
/// in a hundred it picks its best, gets a motion right, and how much what it learned may
/// weigh; for how many spells in a hundred it sets about an attack, and thinks of defending;
/// how many moves it cancels; how much worse than the best it may pick; in how many falls of a
/// hundred it presses to recover, from how many ticks into the fall; and from how many
/// spells of a hundred in which it can do nothing it comes back with something chosen; and
/// how many sightings of a move it takes for what was watched to stand for it.
#[allow(clippy::too_many_arguments)]
const fn level(
    level: u8,
    timing: [u8; 2],
    thinking: [u8; 3],
    percents: [u8; 3],
    sets_about: [u8; 2],
    cancels: u8,
    most_score_loss: i16,
    recovers: [u8; 2],
    wake_up_percent: u8,
    watched_sightings_needed: u8,
) -> Difficulty {
    Difficulty {
        level,
        observation_delay: timing[0],
        own_event_delay: timing[0],
        decision_interval: timing[1],
        shortlist: thinking[0],
        horizon: thinking[1],
        plan_steps: thinking[2],
        best_choice_percent: percents[0],
        recipe_success_percent: percents[1],
        learned_influence_percent: percents[2],
        attack_percent: sets_about[0],
        defence_percent: sets_about[1],
        cancels,
        most_score_loss,
        recovery_percent: recovers[0],
        recovery_delay: recovers[1],
        wake_up_percent,
        watched_sightings_needed,
        weighs_landings: level >= LOWEST_LEVEL_WEIGHING_LANDINGS,
    }
}

/// Levels 1 to 8, in order.
///
/// Recovering from a fall is something a newcomer's opponent rarely does and a strong one
/// nearly always: a person who has just learned to knock someone down should see it stay
/// down. How often a level presses for it is the main of it. How soon it starts is counted
/// in the ticks of the falling state itself, which is short: nine ticks for the stock
/// character knocked off its feet on the ground, and some forty for the longest falls seen.
/// The lowest level starts nine to eighteen ticks in, past the end of a short fall, and the
/// highest three to six.
///
/// What a level does as it gets up, or comes out of a hit or a guarded one, is the last
/// column. The hardest levels always have something chosen for the tick control is back.
/// The lowest has in fewer than half of those times: in the others it comes back with
/// nothing in mind, and decides what to do once it is back, as it decides at any other
/// time: at its pace, seeing as late as it sees, and as willing to attack or to defend as
/// its level is. No level chooses anything, for getting up or once it is up, sooner after
/// what interrupted it than its `own_event_delay`: until then it goes on holding what it
/// held before. Having something ready and being willing to start something are two
/// things, and no level is made easier by being kept from doing anything.
///
/// The numbers of the last three columns were set while a level with nothing in mind was
/// made to wait, and all eight levels were held against the scripted opponents again once
/// it no longer was, with strings and the delay on its own body in. No number
/// was changed for it: where a level
/// had moved, what its readiness and its willingness could give back was within what a
/// row of matches varies by, or cost the level its place over the one below.
///
/// How often levels 4 and 5 get a motion right was set when a slip was taken at once for the
/// best plain candidate, which made a fumble cost next to nothing. Since a slip is the press
/// the motion's last frame really makes, those two levels attacked far less than before, and 50
/// and 55 in a hundred bring them back to what they won against plain attacking play.
const LEVELS: [Difficulty; 8] = [
    level(1, [30, 28], [8, 12, 1], [50, 5, 10], [25, 8], 0, 512, [15, 9], 45, 4),
    level(2, [28, 24], [8, 15, 1], [60, 10, 15], [45, 12], 0, 384, [25, 8], 58, 4),
    level(3, [26, 21], [12, 17, 1], [67, 15, 25], [52, 15], 0, 256, [35, 7], 68, 3),
    level(4, [24, 16], [16, 21, 2], [78, 50, 35], [60, 20], 0, 192, [50, 6], 80, 3),
    level(5, [22, 15], [18, 24, 2], [83, 55, 45], [64, 25], 1, 112, [65, 5], 84, 2),
    level(6, [20, 12], [24, 29, 2], [90, 55, 65], [70, 40], 2, 80, [80, 4], 100, 2),
    level(7, [18, 8], [32, 32, 2], [94, 98, 80], [85, 70], 3, 48, [92, 3], 100, 2),
    level(
        8,
        [15, 5],
        [32, 48, 2],
        [97, 99, 100],
        [100, 100],
        3,
        24,
        [98, 3],
        100,
        2,
    ),
];

impl Difficulty {
    /// The numbers of `level`, which is taken into [`LOWEST_LEVEL`] to [`HIGHEST_LEVEL`].
    pub fn of_level(level: i32) -> &'static Difficulty {
        &LEVELS[(level.clamp(LOWEST_LEVEL, HIGHEST_LEVEL) - LOWEST_LEVEL) as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_harder_level_is_never_given_less() {
        for pair in LEVELS.windows(2) {
            let (easier, harder) = (pair[0], pair[1]);
            assert!(harder.observation_delay <= easier.observation_delay);
            assert!(harder.own_event_delay <= easier.own_event_delay);
            assert!(harder.decision_interval <= easier.decision_interval);
            assert!(harder.shortlist >= easier.shortlist);
            assert!(harder.horizon >= easier.horizon);
            assert!(harder.plan_steps >= easier.plan_steps);
            assert!(harder.best_choice_percent >= easier.best_choice_percent);
            assert!(harder.recipe_success_percent >= easier.recipe_success_percent);
            assert!(harder.attack_percent >= easier.attack_percent);
            assert!(harder.defence_percent >= easier.defence_percent);
            assert!(harder.learned_influence_percent >= easier.learned_influence_percent);
            assert!(harder.cancels >= easier.cancels);
            assert!(harder.most_score_loss <= easier.most_score_loss);
            assert!(harder.recovery_percent >= easier.recovery_percent);
            assert!(harder.recovery_delay <= easier.recovery_delay);
            assert!(harder.wake_up_percent >= easier.wake_up_percent);
            assert!(harder.watched_sightings_needed <= easier.watched_sightings_needed);
            assert!(harder.weighs_landings >= easier.weighs_landings);
        }
    }

    #[test]
    fn the_easiest_level_rarely_recovers_from_a_fall_and_the_hardest_nearly_always() {
        let (easiest, hardest) = (LEVELS[0], LEVELS[LEVELS.len() - 1]);
        assert!(easiest.recovery_percent <= 20, "a newcomer's opponent stays down");
        assert!(hardest.recovery_percent >= 95);
        assert!(hardest.recovery_percent < 100, "and no level recovers every time");
        assert_eq!(
            hardest.wake_up_percent, 100,
            "the hardest level always has something in mind"
        );
        assert!(easiest.wake_up_percent < 50, "and the easiest less than half the time");
        assert!(
            LEVELS.iter().all(|level| level.recovery_delay > 0),
            "so that when a fall's pressing starts is drawn"
        );
    }

    #[test]
    fn no_level_chooses_on_the_tick_something_happens_to_its_own_body() {
        for level in LEVELS {
            assert!(level.own_event_delay > 0, "level {}", level.level);
        }
    }

    #[test]
    fn every_level_but_the_easiest_weighs_its_landings() {
        for level in LEVELS {
            assert_eq!(
                level.weighs_landings,
                level.level != LOWEST_LEVEL as u8,
                "level {}",
                level.level
            );
        }
    }

    #[test]
    fn a_level_out_of_range_is_the_nearest() {
        assert_eq!(Difficulty::of_level(0).level, 1);
        assert_eq!(Difficulty::of_level(4).level, 4);
        assert_eq!(Difficulty::of_level(99).level, 8);
    }
}
