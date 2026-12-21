//! What the computer reads off a fight's players, explods, projectiles, pauses and bars, worked
//! out here from what the fight keeps: the fight itself never needs these answers.

use mugen_characters::CharacterData;
#[cfg(doc)]
use mugen_fight::FightPauses;
use mugen_fight::{
    Explod, FightCharacters, MoveTimes, PauseKind, Player, Projectile, ProjectilePhase, EXPLOD_STAYS,
    EXPLOD_UNTIL_ITS_ACTION_ENDS, NO_PROJECTILE_ACTION, POWER_PER_LEVEL,
};
use mugen_geometry::IVec2;
use mugen_states::{StateDefinition, NEGATIVE_STATE_NUMBERS};

/// What the computer reads of a player's states.
pub trait PlayerReadings {
    /// Whether what it runs on this tick is on its way to a hit, by what its characters' state
    /// code holds ([`StateDefinition::leads_to_a_hit`]): the state it is in, or one of the
    /// negative states it runs. A state that isn't found counts as one that is, and so does any
    /// state of another player's, where its own `SelfState` would go where that player's code
    /// was never read for.
    fn runs_a_state_that_leads_to_a_hit(&self, characters: &FightCharacters) -> bool;

    /// Whether what it runs on this tick may send out what is on its way to a hit
    /// ([`StateDefinition::sends_what_leads_to_a_hit`]), as
    /// [`runs_a_state_that_leads_to_a_hit`](Self::runs_a_state_that_leads_to_a_hit) reads it.
    fn runs_a_state_that_sends_what_leads_to_a_hit(&self, characters: &FightCharacters) -> bool;
}

impl PlayerReadings for Player {
    fn runs_a_state_that_leads_to_a_hit(&self, characters: &FightCharacters) -> bool {
        runs_a_state_that(self, characters, |state| state.leads_to_a_hit)
    }

    fn runs_a_state_that_sends_what_leads_to_a_hit(&self, characters: &FightCharacters) -> bool {
        runs_a_state_that(self, characters, |state| state.sends_what_leads_to_a_hit)
    }
}

/// Whether the state `player` is in, or one of the negative states it runs, is one `marked` says
/// of; always, in a state that isn't found or is another player's.
fn runs_a_state_that(player: &Player, characters: &FightCharacters, marked: impl Fn(&StateDefinition) -> bool) -> bool {
    let Some(index) = player.state_index else {
        return true;
    };
    let owner: &CharacterData = characters.get(player.state_owner);
    if player.state_owner != player.character || marked(owner.states.state(index)) {
        return true;
    }
    let own = &characters.get(player.character).states;
    NEGATIVE_STATE_NUMBERS
        .iter()
        .zip(own.negative_states())
        .any(|(number, index)| {
            index.is_some_and(|index| player.runs_negative_state(*number) && marked(own.state(index)))
        })
}

/// What the computer reads of an explod.
pub trait ExplodReadings {
    /// The last tick, counted from 0 for the tick about to be run, that its owner's state code
    /// reads it on as things stand: `None` for one that stays until removed or goes when its
    /// action has played. One that doesn't move through its owner's hit pause is read that many
    /// ticks longer. What a computer player is told of its own press markers.
    fn last_read_from_now(&self, owner_hit_pause: i32) -> Option<i32>;
}

impl ExplodReadings for Explod {
    fn last_read_from_now(&self, owner_hit_pause: i32) -> Option<i32> {
        if self.remove_time == EXPLOD_STAYS || self.remove_time == EXPLOD_UNTIL_ITS_ACTION_ENDS {
            return None;
        }
        let frozen = if self.ignores_hit_pause {
            0
        } else {
            owner_hit_pause.max(0)
        };
        Some(self.remove_time - self.age + frozen)
    }
}

/// What the computer reads of a projectile.
pub trait ProjectileReadings {
    /// Whether it ends at once when it goes past a bound: it plays no ending, which could still
    /// hit.
    fn ends_at_once_out_of_bounds(&self) -> bool;

    /// Whether the screen shows it ending: it is ending and displays another action than the
    /// one it flew with. An ending that plays the action it flew with, or hasn't started its
    /// own yet, looks on the screen as it did while it flew.
    fn shows_its_ending(&self) -> bool;
}

impl ProjectileReadings for Projectile {
    fn ends_at_once_out_of_bounds(&self) -> bool {
        self.remove_action == NO_PROJECTILE_ACTION
    }

    fn shows_its_ending(&self) -> bool {
        self.phase != ProjectilePhase::Live && self.animation_index != self.flown_animation_index
    }
}

/// The kinds of pause a player would run in: kept as a tick begins, so that whether the pause
/// then in force held the player is told once it is over ([`held_by`](Self::held_by)).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct PausesRunIn {
    pub pause: bool,
    pub super_pause: bool,
}

impl PausesRunIn {
    /// Those a player with what it has left of moving runs in, as the fight lets a player run.
    pub fn with(move_times: &MoveTimes) -> Self {
        Self {
            pause: move_times.in_pause != 0,
            super_pause: move_times.in_super_pause != 0,
        }
    }

    /// Whether a pause of the kind `kind_in_force` on the last tick held a player that, as that
    /// tick began, would run in these. `None` when no pause was in force
    /// ([`FightPauses::kind_in_force`]). Asked before the next tick begins.
    pub fn held_by(self, kind_in_force: Option<PauseKind>) -> Option<bool> {
        kind_in_force.map(|kind| match kind {
            PauseKind::Pause => !self.pause,
            PauseKind::SuperPause => !self.super_pause,
        })
    }
}

/// The least power that draws what a power bar whose fill runs over `range` and its counter show
/// of `shown_power`, for a player whose power can reach `maximum`: what someone who watches the
/// screen knows of it. The bar fills by whole pixels of its range as the motif gives it, which is
/// the coarsest any screen draws it and the same on all of them, and the counter says the whole
/// levels; the power between two pixels shows nowhere. A bar with no range shows empty or full,
/// and the counter alone tells the rest.
///
/// Read on every tick for every enemy: an empty bar, as every round starts with, is read
/// without dividing, and any bar a screen draws in 32 bits, where a 64-bit division is a call
/// on a 32-bit processor and in WebAssembly there.
pub(crate) fn least_power_shown(range: IVec2, shown_power: i32, maximum: i32) -> i32 {
    // An empty bar fills no pixel, and its counter shows no level.
    if shown_power <= 0 {
        return 0;
    }
    // What the counter shows, as `PowerBar::level` reads it.
    let by_the_counter = shown_power / POWER_PER_LEVEL * POWER_PER_LEVEL;
    let maximum = maximum.max(1);
    let steps = (range.y as i64 - range.x as i64).abs() + 1;
    // Nothing worked out below outgrows `steps * (maximum + 1)`, which is so of any bar a
    // screen draws.
    let fits = |steps: &i32| {
        maximum
            .checked_add(1)
            .and_then(|most| steps.checked_mul(most))
            .is_some()
    };
    let by_the_bar = match i32::try_from(steps).ok().filter(fits) {
        Some(steps) => {
            let filled = steps * shown_power.min(maximum) / maximum;
            // The least power that fills as many pixels: what fills them, rounded up.
            (filled * maximum + steps - 1) / steps
        }
        None => bar_too_wide_for_32_bits(steps, shown_power, maximum),
    };
    by_the_bar.max(by_the_counter)
}

/// What [`least_power_shown`] reads of the bar, for a bar wider than any screen draws: in 64
/// bits, out of the way of every tick's code.
#[cold]
#[inline(never)]
fn bar_too_wide_for_32_bits(steps: i64, shown_power: i32, maximum: i32) -> i32 {
    let maximum = maximum as i64;
    let filled = steps * (shown_power as i64).min(maximum) / maximum;
    ((filled * maximum + steps - 1) / steps) as i32
}

#[cfg(test)]
mod tests {
    use mugen_geometry::IVec2;

    use super::*;

    /// [`least_power_shown`] as main reads it, all in 64 bits.
    fn least_power_shown_in_64_bits(range: IVec2, shown_power: i32, maximum: i32) -> i32 {
        let maximum = maximum.max(1) as i64;
        let steps = (range.y as i64 - range.x as i64).abs() + 1;
        let shown = (shown_power as i64).clamp(0, maximum);
        let filled = steps * shown / maximum;
        // The least power that fills as many pixels: what fills them, rounded up.
        let by_the_bar = (filled * maximum + steps - 1) / steps;
        // What the counter shows, as `PowerBar::level` reads it.
        let by_the_counter = (shown_power / POWER_PER_LEVEL * POWER_PER_LEVEL) as i64;
        by_the_bar.max(by_the_counter) as i32
    }

    #[test]
    fn the_power_shown_is_read_in_32_bits_as_in_64() {
        // Bars of every width, the widest 32 bits hold and just past them for one point of
        // power, and the widest two ranges' ends can make.
        let widest_for_one_point = (i32::MAX / 2) - 1;
        let ranges = [
            IVec2::ZERO,
            IVec2::new(0, 1),
            IVec2::new(0, 99),
            IVec2::new(50, -50),
            IVec2::new(-1000, 1000),
            IVec2::new(0, widest_for_one_point - 1),
            IVec2::new(0, widest_for_one_point),
            IVec2::new(0, widest_for_one_point + 1),
            IVec2::new(0, i32::MAX),
            IVec2::new(i32::MIN, i32::MAX),
        ];
        let maximums = [
            i32::MIN,
            -1,
            0,
            1,
            2,
            999,
            1000,
            3000,
            9999,
            65_535,
            i32::MAX / 2,
            i32::MAX,
        ];
        let mut compared = 0;
        for range in ranges {
            for maximum in maximums {
                let powers = (-5_000..=12_000).step_by(7).chain([
                    i32::MIN,
                    -1,
                    0,
                    1,
                    maximum.saturating_sub(1),
                    maximum,
                    i32::MAX,
                ]);
                for shown_power in powers {
                    // Where the 64-bit reading doesn't outgrow 64 bits itself.
                    let steps = (range.y as i64 - range.x as i64).abs() + 1;
                    if steps.checked_mul(maximum.max(1) as i64 + 1).is_none() {
                        continue;
                    }
                    assert_eq!(
                        least_power_shown(range, shown_power, maximum),
                        least_power_shown_in_64_bits(range, shown_power, maximum),
                        "{range} {shown_power} of {maximum}"
                    );
                    compared += 1;
                }
            }
        }
        assert!(compared > 250_000, "{compared} readings compared");
    }

    #[test]
    fn the_power_seen_is_as_fine_as_the_bar_is_drawn_and_never_more_than_there_is() {
        // 100 pixels for 3000 points: a pixel is 30 points.
        let range = IVec2::new(0, 99);
        assert_eq!(least_power_shown(range, 0, 3000), 0);
        assert_eq!(least_power_shown(range, 29, 3000), 0, "under a pixel shows nothing");
        assert_eq!(least_power_shown(range, 30, 3000), 30);
        assert_eq!(least_power_shown(range, 59, 3000), 30);
        assert_eq!(least_power_shown(range, 3000, 3000), 3000);
        for power in 0..=3000 {
            let seen = least_power_shown(range, power, 3000);
            assert!(seen <= power && power - seen < 30, "{power} seen as {seen}");
        }
    }

    #[test]
    fn the_counter_tells_whole_levels_where_the_bar_is_coarser() {
        // A bar of 7 pixels fills one at each 429 points; the counter says 1000 at 1000.
        let range = IVec2::new(10, 4);
        assert_eq!(least_power_shown(range, 1000, 3000), 1000);
        assert_eq!(least_power_shown(range, 1200, 3000), 1000);
        // No range at all: empty until full, and the levels by the counter.
        let none = IVec2::ZERO;
        assert_eq!(least_power_shown(none, 999, 3000), 0);
        assert_eq!(least_power_shown(none, 2500, 3000), 2000);
        assert_eq!(least_power_shown(none, 3000, 3000), 3000);
    }

    #[test]
    fn who_was_held_is_who_had_no_time_to_move_in_the_kind_in_force() {
        let moving = |in_pause, in_super_pause| {
            PausesRunIn::with(&MoveTimes {
                in_pause,
                in_super_pause,
            })
        };
        let pauser = moving(0, 5);
        let others = moving(0, 0);
        assert_eq!(others.held_by(None), None, "nothing in force");
        assert_eq!(
            pauser.held_by(Some(PauseKind::SuperPause)),
            Some(false),
            "it moves in its super pause"
        );
        assert_eq!(others.held_by(Some(PauseKind::SuperPause)), Some(true));
        assert_eq!(
            pauser.held_by(Some(PauseKind::Pause)),
            Some(true),
            "it has no time to move in a pause"
        );
        assert_eq!(moving(1, 0).held_by(Some(PauseKind::Pause)), Some(false));
    }
}
