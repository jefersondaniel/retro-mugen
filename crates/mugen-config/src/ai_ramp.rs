//! [`AiRamp`]: how much harder the computer plays as arcade mode, team arcade or survival goes
//! on.

use mugen_geometry::Vec2;
use mugen_text::{TextSection, ValueSource};

/// The levels the computer plays at.
pub(crate) const EASIEST_LEVEL: i32 = 1;
pub(crate) const HARDEST_LEVEL: i32 = 8;
/// `[Options] Difficulty` when it isn't given: the stock `mugen.cfg`'s.
pub(crate) const DEFAULT_DIFFICULTY: i32 = 4;

/// `[Arcade] arcade.AIramp.start` and `.end`, or `team.AIramp`'s or `survival.AIramp`'s: what is
/// added to the difficulty at each match. It is `start_offset` until `start_match` matches have
/// been won, `end_offset` from `end_match`, and rises linearly between them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct AiRamp {
    pub start_match: i32,
    pub start_offset: i32,
    pub end_match: i32,
    pub end_offset: i32,
}

impl AiRamp {
    /// The stock `mugen.cfg`'s ramps, which a `mugen.cfg` that leaves out a key takes its pair
    /// from, as Ikemen-GO takes a missing key from its default configuration. The numbers are
    /// the stock file's `arcade.AIramp`, `team.AIramp` and `survival.AIramp`.
    pub(crate) const STOCK_ARCADE: AiRamp = AiRamp::new(2, 0, 4, 2);
    pub(crate) const STOCK_TEAM: AiRamp = AiRamp::new(1, 0, 3, 2);
    pub(crate) const STOCK_SURVIVAL: AiRamp = AiRamp::new(0, -3, 16, 4);

    const fn new(start_match: i32, start_offset: i32, end_match: i32, end_offset: i32) -> Self {
        Self {
            start_match,
            start_offset,
            end_match,
            end_offset,
        }
    }

    /// Reads `<prefix>.AIramp.start` and `<prefix>.AIramp.end`, each `matches won, offset`. A
    /// missing or blank one, or a number missing from one, is `unwritten`'s.
    pub(crate) fn from_section(section: &TextSection, prefix: &str, unwritten: AiRamp) -> Self {
        let read = |key: &str, default: Vec2| {
            let point = section.get_or(&format!("{prefix}.AIramp.{key}"), default);
            (point.x as i32, point.y as i32)
        };
        let point = |matches: i32, offset: i32| Vec2::new(matches as f32, offset as f32);
        let (start_match, start_offset) = read("start", point(unwritten.start_match, unwritten.start_offset));
        let (end_match, end_offset) = read("end", point(unwritten.end_match, unwritten.end_offset));
        Self::new(start_match, start_offset, end_match, end_offset)
    }

    /// The level the computer plays at after `matches_won` matches, from `difficulty`. Follows
    /// Ikemen-GO:
    /// - the levels at either end, `difficulty` plus `start_offset` and plus `end_offset`, are
    ///   each kept between the easiest and the hardest level first;
    /// - until `start_match` matches have been won it is the start level, and from `end_match`
    ///   on the end level;
    /// - between them it moves from one to the other in equal steps for each match won, and
    ///   the whole level it has reached is the one played, as a character's `AILevel` reads it:
    ///   halfway between 4 and 5 is 4.
    pub fn level(&self, difficulty: i32, matches_won: i32) -> i32 {
        let start_level = level_at_end(difficulty, self.start_offset);
        let end_level = level_at_end(difficulty, self.end_offset);
        if matches_won <= self.start_match {
            return start_level;
        }
        if matches_won > self.end_match {
            return end_level;
        }
        // Here start_match < matches_won <= end_match, so the span is at least one match. Wide
        // numbers keep any written match counts from overflowing. Rounding the rise down keeps
        // the level between the two ends, so within the levels.
        let won_since_start = i64::from(matches_won) - i64::from(self.start_match);
        let span = i64::from(self.end_match) - i64::from(self.start_match);
        let rise = i64::from(end_level - start_level);
        let reached = i64::from(start_level) + (won_since_start * rise).div_euclid(span);
        reached as i32
    }
}

/// The level at one end of a ramp: `difficulty` and that end's offset, kept within the levels.
fn level_at_end(difficulty: i32, offset: i32) -> i32 {
    difficulty.saturating_add(offset).clamp(EASIEST_LEVEL, HARDEST_LEVEL)
}

#[cfg(test)]
mod tests {
    use mugen_text::TextFile;

    use super::*;

    #[test]
    fn rises_as_mugen_cfg_describes() {
        let file = TextFile::parse("[Arcade]\narcade.AIramp.start = 2, 0\narcade.AIramp.end = 4, 2\n");
        let ramp = AiRamp::from_section(file.section("Arcade").unwrap(), "arcade", AiRamp::default());
        // mugen.cfg's own example: six matches at level 4.
        let levels: Vec<i32> = (0..6).map(|won| ramp.level(4, won)).collect();
        assert_eq!(levels, [4, 4, 4, 5, 6, 6]);
        // At level 7 the end, 9, is the hardest level, 8, before the ramp rises to it.
        let levels: Vec<i32> = (0..6).map(|won| ramp.level(7, won)).collect();
        assert_eq!(levels, [7, 7, 7, 7, 8, 8]);
        let levels: Vec<i32> = (0..6).map(|won| ramp.level(8, won)).collect();
        assert_eq!(levels, [8; 6], "never past the hardest level");
    }

    #[test]
    fn a_falling_ramp_and_a_missing_one() {
        let file = TextFile::parse("[Arcade]\narcade.AIramp.start = 1, 2\narcade.AIramp.end = 5, -1\n");
        let ramp = AiRamp::from_section(file.section("Arcade").unwrap(), "arcade", AiRamp::STOCK_ARCADE);
        // From 6 down to 3 over four matches: 5.25, 4.5 and 3.75 are played at 5, 4 and 3.
        let levels: Vec<i32> = (0..7).map(|won| ramp.level(4, won)).collect();
        assert_eq!(levels, [6, 6, 5, 4, 3, 3, 3]);
        let levels: Vec<i32> = (0..7).map(|won| ramp.level(1, won)).collect();
        // From 3 down to 1, its end of 0 kept at the easiest level: 2.5, 2, 1.5 and 1.
        assert_eq!(levels, [3, 3, 2, 2, 1, 1, 1], "never under the easiest level");
        let missing = TextFile::parse("[Arcade]\n");
        let missing = missing.section("Arcade").unwrap();
        assert_eq!(
            AiRamp::from_section(missing, "arcade", AiRamp::STOCK_ARCADE),
            AiRamp::STOCK_ARCADE,
            "missing keys take the stock pairs"
        );
        let partly = TextFile::parse("[Arcade]\narcade.AIramp.start = 3\narcade.AIramp.end =\n");
        let partly = AiRamp::from_section(partly.section("Arcade").unwrap(), "arcade", AiRamp::STOCK_ARCADE);
        assert_eq!(
            partly,
            AiRamp {
                start_match: 3,
                ..AiRamp::STOCK_ARCADE
            },
            "a missing number or a blank pair is the stock one's"
        );
        let level_ramp = AiRamp::new(2, 1, 2, 3);
        let levels: Vec<i32> = (0..5).map(|won| level_ramp.level(4, won)).collect();
        assert_eq!(levels, [5, 5, 5, 7, 7], "a ramp that starts and ends together jumps");
    }

    #[test]
    fn the_team_ramp_is_read_beside_the_arcade_one() {
        let file = TextFile::parse(
            "[Arcade]\narcade.AIramp.start = 2, 0\narcade.AIramp.end = 4, 2\n\
             team.AIramp.start = 1, 0\nteam.AIramp.end = 3, 2\n",
        );
        let section = file.section("Arcade").unwrap();
        let team = AiRamp::from_section(section, "team", AiRamp::default());
        // The stock mugen.cfg's: at level 4, by matches won.
        let levels: Vec<i32> = (0..5).map(|won| team.level(4, won)).collect();
        assert_eq!(levels, [4, 4, 5, 6, 6]);
        assert_ne!(team, AiRamp::from_section(section, "arcade", AiRamp::default()));
        assert_eq!(team, AiRamp::STOCK_TEAM);
    }

    #[test]
    fn survival_rises_by_match_from_the_difficulty() {
        let file = TextFile::parse("[Arcade]\nsurvival.AIramp.start = 0, -3\nsurvival.AIramp.end = 16, 4\n");
        let survival = AiRamp::from_section(file.section("Arcade").unwrap(), "survival", AiRamp::default());
        assert_eq!(survival, AiRamp::STOCK_SURVIVAL);
        // The stock ramp at level 4 over its first 17 opponents, as Ikemen-GO's default
        // configuration lists it: from 1 to 8 in sixteen steps of 7/16.
        let levels: Vec<i32> = (0..17).map(|won| survival.level(4, won)).collect();
        assert_eq!(levels, [1, 1, 1, 2, 2, 3, 3, 4, 4, 4, 5, 5, 6, 6, 7, 7, 8]);
        assert_eq!(survival.level(4, 40), 8, "and the end level after");
        // At level 6 it starts at 3 and reaches 8 sooner.
        let levels: Vec<i32> = (0..17).map(|won| survival.level(6, won)).collect();
        assert_eq!(levels, [3, 3, 3, 3, 4, 4, 4, 5, 5, 5, 6, 6, 6, 7, 7, 7, 8]);
    }
}
