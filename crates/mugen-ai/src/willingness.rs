//! [`Willingness`]: whether a computer player thinks of attacking, and of defending, just now.
//!
//! Someone who plays well sets about an attack whenever one is worth it and defends against
//! whatever they see coming. Someone who doesn't play much hesitates between attacks, and for
//! spells doesn't think of defending at all. A level below the hardest is given that: for a
//! third of a second at a time it does or doesn't think of each, as often in a hundred as its
//! level says ([`Difficulty::attack_percent`], [`Difficulty::defence_percent`]). While it
//! doesn't think of attacking, its attacks and the jump at its opponent that starts one aren't
//! among what it weighs. While it doesn't think of defending, guarding isn't, nor the jump
//! back or up that gets it out of the way: left with those, a level that doesn't guard hops
//! about instead, which is defending by another name. It walks in, waits, or does whichever
//! of the two it does think of.
//!
//! This is what makes a level something to a person. Against someone who guards little, who
//! attacks more often wins, whatever else a level is given less of: so a weaker level is one
//! that is less busy and less careful, and it is no weaker by seeing later or choosing worse.
//!
//! A spell lasts the same at every level. Were it drawn at every decision, a level that
//! decides more often would let go of its guard more often in the middle of what it guards.
//!
//! It takes nothing from what an action is expected to come to, and it never picks a worse
//! attack: it is about whether, not about which. What cancels into a move that touched is under
//! way already and isn't held back by it.

use mugen_random::Random;

use crate::Difficulty;

/// For how many of its player's ticks one draw holds: a third of a second.
pub const SPELL_TICKS: u32 = 20;
/// What a share in a hundred is of.
const WHOLE_PERCENT: u8 = 100;

/// What a computer player thinks of during the spell under way.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Willingness {
    /// It sets about an attack when one is worth it.
    pub attacks: bool,
    /// Defending is something it thinks of.
    pub defends: bool,
    /// Its player's tick when this was drawn, and whether it was drawn at all.
    since: u32,
    drawn: bool,
}

impl Default for Willingness {
    fn default() -> Self {
        Self::WHOLE
    }
}

impl Willingness {
    /// Thinks of everything: what the hardest level always does, and what any does before
    /// its first decision.
    pub const WHOLE: Self = Self {
        attacks: true,
        defends: true,
        since: 0,
        drawn: false,
    };

    /// Thinking of what is said, for as long as nothing is drawn in its place.
    pub const fn thinking_of(attacks: bool, defends: bool) -> Self {
        Self {
            attacks,
            defends,
            ..Self::WHOLE
        }
    }

    /// This, or what is drawn in its place on its player's tick `tick` when its spell is
    /// over. A share of a hundred in a hundred takes no draw.
    pub fn renewed(self, tick: u32, difficulty: &Difficulty, random: &mut Random) -> Self {
        if self.drawn && tick.wrapping_sub(self.since) < SPELL_TICKS {
            return self;
        }
        let mut happens =
            |percent: u8| percent >= WHOLE_PERCENT || random.new_int(1, WHOLE_PERCENT as i32) <= percent as i32;
        Self {
            attacks: happens(difficulty.attack_percent),
            defends: happens(difficulty.defence_percent),
            since: tick,
            drawn: true,
        }
    }

    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(self.since);
        fold((self.drawn as u32) << 2 | (self.attacks as u32) << 1 | self.defends as u32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hardest_level_thinks_of_everything_and_draws_nothing() {
        let hardest = Difficulty::of_level(crate::HIGHEST_LEVEL);
        let mut random = Random::new(7);
        let untouched = random;
        let mut willingness = Willingness::WHOLE;
        for tick in 0..10 * SPELL_TICKS {
            willingness = willingness.renewed(tick, hardest, &mut random);
            assert!(willingness.attacks && willingness.defends);
        }
        assert_eq!(random, untouched);
    }

    #[test]
    fn a_draw_holds_for_a_spell_and_no_longer() {
        let easiest = Difficulty::of_level(crate::LOWEST_LEVEL);
        let mut random = Random::new(7);
        let first = Willingness::WHOLE.renewed(100, easiest, &mut random);
        let after_first = random;
        let held = first.renewed(100 + SPELL_TICKS - 1, easiest, &mut random);
        assert_eq!(held, first);
        assert_eq!(random, after_first, "nothing is drawn while a spell lasts");
        let next = first.renewed(100 + SPELL_TICKS, easiest, &mut random);
        assert_ne!(random, after_first, "a new spell is drawn for");
        assert_eq!(next.since, 100 + SPELL_TICKS);
    }

    #[test]
    fn the_easiest_level_thinks_of_each_about_as_often_as_its_share() {
        let easiest = Difficulty::of_level(crate::LOWEST_LEVEL);
        let mut random = Random::new(7);
        const SPELLS: u32 = 4000;
        let mut willingness = Willingness::WHOLE;
        let (mut attacks, mut defends) = (0, 0);
        for spell in 0..SPELLS {
            willingness = willingness.renewed(spell * SPELL_TICKS, easiest, &mut random);
            attacks += willingness.attacks as u32;
            defends += willingness.defends as u32;
        }
        let near = |count: u32, percent: u8| (count * 100 / SPELLS).abs_diff(percent as u32) <= 3;
        assert!(near(attacks, easiest.attack_percent), "{attacks} of {SPELLS}");
        assert!(near(defends, easiest.defence_percent), "{defends} of {SPELLS}");
    }
}
