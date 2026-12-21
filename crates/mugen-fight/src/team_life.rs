//! How much life each player starts a match with, worked out as the match starts: its character's,
//! raised for a lone player against a team, where survival has its own for a person's team in turns;
//! and how much a side that wins a round under team rules gets back.

use mugen_expressions::TeamMode;

use crate::team::other_side;
use crate::{Teams, SIDE_COUNT};

/// `[Options] Life` that leaves a character's life as it is, which is what it is written against.
pub const FULL_LIFE_PERCENT: i32 = 100;
/// `Team.1VS2Life` in the stock `mugen.cfg`.
pub const STOCK_SINGLE_AGAINST_SIMUL_LIFE: i32 = 150;
/// The multiplier that leaves a side's life as it is.
const UNCHANGED_LIFE: f32 = 1.0;
/// The least life a player starts with, whatever the options. Follows Ikemen-GO.
const LEAST_LIFE: i32 = 1;

/// What the life of each side's players is multiplied by. Follows Ikemen-GO: a lone player facing
/// a team, in Simul or in turns, has `single_against_simul_life` percent of its life; every other
/// side keeps its own.
pub fn team_life_multipliers(teams: &Teams, single_against_simul_life: i32) -> [f32; SIDE_COUNT] {
    std::array::from_fn(|side| {
        let alone = teams.mode_of(side) == TeamMode::Single;
        let facing_a_team = teams.mode_of(other_side(side)) != TeamMode::Single;
        if alone && facing_a_team {
            single_against_simul_life as f32 / FULL_LIFE_PERCENT as f32
        } else {
            UNCHANGED_LIFE
        }
    })
}

/// What each side's life is multiplied by in a match between `teams`: the team rules', in
/// survival too, where the endless team counts as the team it is, with a person's team in turns
/// given survival's own instead.
pub fn match_life_multipliers(teams: &Teams, single_against_simul_life: i32) -> [f32; SIDE_COUNT] {
    let mut multipliers = team_life_multipliers(teams, single_against_simul_life);
    if let Some(endless) = teams.endless() {
        for (side, multiplier) in multipliers.iter_mut().enumerate() {
            if side != endless.side && teams.fights_in_turns(side) {
                *multiplier = survival_turns_life(teams.member_count(side));
            }
        }
    }
    multipliers
}

/// What the life of each member of a person's team of `members` in turns is multiplied by in
/// survival. Our own rule, after Ikemen-GO's shared life for turns: the life is shared out among
/// the members, so the whole team holds as much as one lone player.
pub fn survival_turns_life(members: usize) -> f32 {
    UNCHANGED_LIFE / members.max(1) as f32
}

/// What a side gets back for a round it wins in a match between `teams`: the team rules' share,
/// and nothing without team rules. Follows Ikemen-GO, which gives any team the same share.
pub fn round_life_recovery(teams: &Teams) -> Option<LifeRecovery> {
    teams.under_team_rules().then_some(TEAM_LIFE_RECOVERY)
}

/// How much of its life a side that wins a round gets back, in percent of what it can have.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LifeRecovery {
    /// What it gets back whatever the round, in percent of its life.
    pub base: f32,
    /// What it gets back for a round won at once, in percent of its life, shrinking to nothing
    /// as the round's time runs out.
    pub bonus: f32,
}

/// What a side gets back under team rules. Follows Ikemen-GO's defaults: no base, and 27.5% of
/// its life for the share of the round's time left.
pub const TEAM_LIFE_RECOVERY: LifeRecovery = LifeRecovery { base: 0.0, bonus: 27.5 };

impl LifeRecovery {
    /// The life points a player of `life_maximum` gets back for a round won with `time_left`
    /// ticks on its timer after `fought_ticks` of fighting; a negative `time_left` is a round
    /// with no timer.
    /// Follows Ikemen-GO: the base and the bonus are taken as life points, the bonus times the
    /// share of the round's time left (the time left out of the time left and the time fought),
    /// and the sum rounded once to the nearest point. A round with no timer has no time running
    /// out, so it gives the whole bonus.
    pub fn life_back(&self, life_maximum: i32, time_left: i32, fought_ticks: i32) -> i32 {
        let time_left_share = if time_left < 0 {
            1.0
        } else {
            let round_ticks = time_left + fought_ticks.max(0);
            if round_ticks == 0 {
                0.0
            } else {
                time_left as f32 / round_ticks as f32
            }
        };
        let percent_of_life = |percent: f32| life_maximum as f32 * percent / FULL_LIFE_PERCENT as f32;
        (percent_of_life(self.base) + percent_of_life(self.bonus) * time_left_share).round() as i32
    }

    /// `life`, out of `life_maximum`, with [`LifeRecovery::life_back`] added, up to the maximum.
    pub fn recovered(&self, life: i32, life_maximum: i32, time_left: i32, fought_ticks: i32) -> i32 {
        (life + self.life_back(life_maximum, time_left, fought_ticks)).clamp(0, life_maximum)
    }
}

/// The life of a character of `life` on a side whose life is multiplied by `multiplier`, with
/// `[Options] Life` at `life_percent`.
///
/// Follows Ikemen-GO: the character's life times `Life` percent, then times the side's
/// multiplier, cut down to a whole point, and never below one.
pub(crate) fn scaled_life(life: i32, multiplier: f32, life_percent: i32) -> i32 {
    let percent_of_life = f64::from(life) * f64::from(life_percent) / f64::from(FULL_LIFE_PERCENT);
    let scaled = percent_of_life * f64::from(multiplier);
    (scaled.floor() as i32).max(LEAST_LIFE)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::{Controller, RootPlayer, TeamMember};

    fn member(character: usize) -> TeamMember {
        TeamMember {
            character,
            palette_number: 1,
            controller: Controller::Computer { level: 4 },
        }
    }

    fn one_against_two() -> Teams {
        Teams::new(&[
            RootPlayer::alone_on(0),
            RootPlayer::alone_on(1),
            RootPlayer::partner_on(1, 2, Controller::Computer { level: 4 }),
        ])
    }

    #[test]
    fn a_lone_player_against_two_has_the_life_team_1vs2life_gives() {
        let multipliers = team_life_multipliers(&one_against_two(), STOCK_SINGLE_AGAINST_SIMUL_LIFE);
        assert_eq!(multipliers, [1.5, 1.0]);
    }

    #[test]
    fn even_teams_keep_their_life() {
        assert_eq!(team_life_multipliers(&Teams::versus(), 150), [1.0, 1.0]);
        let turns = Teams::versus()
            .with_turns(0, &[member(2), member(3)])
            .with_turns(1, &[member(4), member(5), member(6)]);
        assert_eq!(team_life_multipliers(&turns, 150), [1.0, 1.0]);
    }

    #[test]
    fn a_lone_player_against_a_team_in_turns_is_raised_too() {
        let teams = Teams::versus().with_turns(1, &[member(2), member(3)]);
        assert_eq!(team_life_multipliers(&teams, 200), [2.0, 1.0]);
    }

    #[test]
    fn a_simul_side_against_a_turns_side_keeps_its_life() {
        let teams = one_against_two().with_turns(0, &[member(3), member(4)]);
        assert_eq!(team_life_multipliers(&teams, 150), [1.0, 1.0]);
    }

    /// The stock `RoundTime` and ticks a count.
    const ROUND_COUNTS: i32 = 99;
    const FRAMES_PER_COUNT: i32 = 60;

    #[test]
    fn what_a_rounds_winner_gets_back_shrinks_with_fought_time() {
        let round_ticks = ROUND_COUNTS * FRAMES_PER_COUNT;
        assert_eq!(TEAM_LIFE_RECOVERY.life_back(1000, round_ticks, 0), 275);
        let half = round_ticks / 2;
        assert_eq!(
            TEAM_LIFE_RECOVERY.life_back(1000, round_ticks - half, half),
            138,
            "137.5 points, rounded once"
        );
        assert_eq!(
            TEAM_LIFE_RECOVERY.life_back(1000, 0, round_ticks),
            0,
            "the time ran out"
        );
        assert_eq!(TEAM_LIFE_RECOVERY.recovered(300, 1000, round_ticks, 0), 575);
        assert_eq!(
            TEAM_LIFE_RECOVERY.recovered(900, 1000, round_ticks, 0),
            1000,
            "up to the maximum"
        );
    }

    #[test]
    fn the_life_back_is_rounded_once_in_life_points() {
        // A life of 333 and a third of the round fought: 27.5% of 333 is 91.575 points, two
        // thirds of it 61.05, so 61 back; a share rounded to thousandths first (183) and then
        // cut toward zero would give 60.
        let round_ticks = 3 * FRAMES_PER_COUNT;
        assert_eq!(
            TEAM_LIFE_RECOVERY.life_back(333, 2 * FRAMES_PER_COUNT, FRAMES_PER_COUNT),
            61
        );
        assert_eq!(
            TEAM_LIFE_RECOVERY.recovered(100, 333, round_ticks - FRAMES_PER_COUNT, FRAMES_PER_COUNT),
            161
        );
        let with_a_base = LifeRecovery {
            base: 12.5,
            bonus: 27.5,
        };
        assert_eq!(
            with_a_base.life_back(333, round_ticks - FRAMES_PER_COUNT, FRAMES_PER_COUNT),
            103,
            "41.625 + 61.05 points, rounded once"
        );
    }

    #[test]
    fn the_share_goes_by_the_rounds_own_time() {
        let short_round = 30 * FRAMES_PER_COUNT;
        let fought = 15 * FRAMES_PER_COUNT;
        assert_eq!(
            TEAM_LIFE_RECOVERY.life_back(1000, short_round - fought, fought),
            138,
            "half of a 30-count round is half of the bonus"
        );
    }

    #[test]
    fn a_round_with_no_timer_gives_the_whole_bonus() {
        let no_timer = -1;
        assert_eq!(TEAM_LIFE_RECOVERY.life_back(1000, no_timer, 100_000), 275);
    }

    #[test]
    fn survival_shares_a_turns_teams_life_among_its_members() {
        assert_eq!(survival_turns_life(1), 1.0);
        assert_eq!(survival_turns_life(4), 0.25);
    }

    #[test]
    fn against_the_endless_team_the_team_rules_hold_but_for_a_turns_team() {
        let single = Teams::versus().with_endless_team(1);
        assert_eq!(
            match_life_multipliers(&single, 150),
            [1.5, 1.0],
            "a lone person faces a team"
        );
        let simul = one_against_two().with_endless_team(1);
        assert_eq!(
            match_life_multipliers(&simul, 200),
            [2.0, 1.0],
            "a simul endless team too"
        );
        let pair = Teams::new(&[
            RootPlayer::alone_on(0),
            RootPlayer::partner_on(0, 1, Controller::Computer { level: 4 }),
            RootPlayer::alone_on(1),
        ])
        .with_endless_team(1);
        assert_eq!(match_life_multipliers(&pair, 150), [1.0, 1.0], "a pair isn't alone");
        assert_eq!(round_life_recovery(&single), Some(TEAM_LIFE_RECOVERY));
        let turns = Teams::versus()
            .with_turns(0, &[member(0), member(2)])
            .with_endless_team(1);
        assert_eq!(match_life_multipliers(&turns, 150), [0.5, 1.0]);
        assert_eq!(round_life_recovery(&turns), Some(TEAM_LIFE_RECOVERY));
    }

    #[test]
    fn life_is_scaled_by_the_option_then_the_side_and_rounded_down() {
        assert_eq!(scaled_life(1000, 1.0, FULL_LIFE_PERCENT), 1000);
        assert_eq!(scaled_life(1000, 1.5, FULL_LIFE_PERCENT), 1500);
        assert_eq!(scaled_life(1000, 1.0, 50), 500);
        assert_eq!(
            scaled_life(1000, 1.0, 70),
            700,
            "a share the option writes whole stays whole"
        );
        assert_eq!(scaled_life(1000, 1.5, 33), 495, "330 points, then half again");
        assert_eq!(scaled_life(999, 1.0, 50), 499, "499.5 points, cut down");
        assert_eq!(scaled_life(1000, survival_turns_life(3), FULL_LIFE_PERCENT), 333);
    }

    #[test]
    fn life_is_never_scaled_below_one_point() {
        assert_eq!(scaled_life(1000, 1.0, 0), LEAST_LIFE);
        assert_eq!(scaled_life(1, 0.25, FULL_LIFE_PERCENT), LEAST_LIFE);
    }
}
