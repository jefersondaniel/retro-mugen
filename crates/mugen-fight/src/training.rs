//! [`Training`]: what a fight of training mode adds, the dummy and its rules.
//!
//! In training nobody is knocked out, no round is won, and the timer doesn't run, so the one
//! round never ends. Follows Ikemen-GO, whose training keeps everyone standing as `NoKO` does: a
//! player's life can run out, and it isn't knocked out for it.
//!
//! Each player follows training's rules once a tick, before its states run, hit pause or not.
//! Follows Ikemen-GO:
//!
//! - As the round starts, before its intro, each side's power is filled up.
//! - A root player out of being hit for [`LIFE_REFILL_IDLE_TICKS`] ticks in a row gets its life
//!   back, and again after as many more. One with control for [`POWER_REFILL_IDLE_TICKS`] ticks
//!   in a row fills its side's power, and again after as many more. Each wait has its own count,
//!   and a helper's idleness counts for neither, nor gets it either.
//! - A player, a helper too, that has lain in the knocked-out state for [`GET_UP_TICKS`] ticks
//!   gets up: it goes to the state of getting up in its own states, as `SelfState` sends it.
//!
//! The dummy, the root player of the side the person doesn't play, is played as
//! [`DummySettings`] say: by a short cooperative script ([`CooperativeDummy`]), by the computer
//! at a level, or by the other person. The [`TrainingMenu`] sets them while the fight is paused.

mod cooperative_dummy;
mod dummy_settings;
mod training_menu;

pub(crate) use cooperative_dummy::{CooperativeDummy, DummySight};
pub use dummy_settings::{ButtonJam, DummyControl, DummyDistance, DummySettings, DummyStance, GuardMode};
pub use training_menu::{TrainingMenu, TrainingMenuItem, TrainingMenuMove};

use mugen_expressions::{cell, MoveType};

use crate::being_hit::KNOCKED_OUT_STATE;
use crate::fight_tick::FightWorld;
use crate::{RoundPhase, MOST_ROOT_PLAYERS};

/// How many ticks in a row a root player has control before its side's power is filled up.
const POWER_REFILL_IDLE_TICKS: i32 = 60;
/// How many ticks in a row a root player is out of being hit before its life is filled up.
const LIFE_REFILL_IDLE_TICKS: i32 = 60;
/// How many ticks a player lies in the knocked-out state before it is made to get up.
const GET_UP_TICKS: i32 = 90;
/// `common1.cns`'s state of getting up from lying down.
const GETTING_UP_STATE: i32 = 5120;

/// What makes a fight one of training mode.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TrainingRules {
    /// The dummy's side.
    pub dummy_side: usize,
    /// The level the menu's AI level starts at: `[Options] Difficulty`.
    pub dummy_level: i32,
}

/// Training's dummy and what its rules count, from tick to tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Training {
    /// The dummy's root slot.
    pub dummy_slot: usize,
    pub dummy: DummySettings,
    pub(crate) script: CooperativeDummy,
    /// How long each root player has been idle, by its slot, as the refills count it.
    idle_ticks: [IdleTicks; MOST_ROOT_PLAYERS],
}

/// How long a root player has been idle, as each of training's refills counts it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct IdleTicks {
    /// Ticks in a row out of being hit, which its life waits for.
    out_of_hits: i32,
    /// Ticks in a row with control, which its side's power waits for.
    in_control: i32,
}

/// What a root player gets back on a tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Refills {
    life: bool,
    power: bool,
}

impl IdleTicks {
    /// Counts a tick of a root player, being hit or not and with control or not: the refills it
    /// has waited for, each count starting again once it gives its refill.
    fn count(&mut self, being_hit: bool, has_control: bool) -> Refills {
        self.out_of_hits = if being_hit {
            0
        } else {
            self.out_of_hits.saturating_add(1)
        };
        self.in_control = if has_control {
            self.in_control.saturating_add(1)
        } else {
            0
        };
        let refills = Refills {
            life: self.out_of_hits >= LIFE_REFILL_IDLE_TICKS,
            power: self.in_control >= POWER_REFILL_IDLE_TICKS,
        };
        if refills.life {
            self.out_of_hits = 0;
        }
        if refills.power {
            self.in_control = 0;
        }
        refills
    }
}

impl Training {
    pub(crate) fn new(dummy_slot: usize, rules: TrainingRules) -> Self {
        Self {
            dummy_slot,
            dummy: DummySettings::at_start(rules.dummy_level),
            script: CooperativeDummy::default(),
            idle_ticks: [IdleTicks::default(); MOST_ROOT_PLAYERS],
        }
    }
}

impl FightWorld<'_> {
    /// Training's rules for the player in `slot`, as the module says. Outside training it does
    /// nothing.
    ///
    /// Out of line, so that fights other than training's don't carry its code through each
    /// player's tick: on the slowest targets a tick's code starts out of the caches.
    #[inline(never)]
    pub(crate) fn follow_training_rules(&mut self, slot: usize) {
        let Some(training) = self.training.as_deref_mut() else {
            return;
        };
        let player = &self.players[slot];
        let round_starts = self.round.phase() == RoundPhase::PreIntro;
        let mut refills = Refills::default();
        let mut fills_power = false;
        if player.helper.is_none() {
            if let Some(idle) = training.idle_ticks.get_mut(slot) {
                if round_starts {
                    *idle = IdleTicks::default();
                    fills_power = true;
                }
                refills = idle.count(player.move_type() == MoveType::BeingHit, player.has_control());
            }
        }
        let side = player.side;
        let (power_maximum, life_maximum) = (player.power_maximum(), player.life_maximum());
        let gets_up = player.state_number() == KNOCKED_OUT_STATE
            && player.time() >= GET_UP_TICKS
            && player.cells[cell::ALIVE] != 0;
        if fills_power || refills.power {
            self.set_side_power(side, power_maximum);
        }
        if refills.life {
            self.land_life(slot, life_maximum);
        }
        if gets_up {
            let player = &mut self.players[slot];
            player.state_owner = player.character;
            self.change_state(slot, GETTING_UP_STATE);
        }
    }
}

crate::digest_fields!(TrainingRules {
    dummy_side,
    dummy_level
});
impl Training {
    /// Mixes it into `hasher`, with what it keeps for the slots of `players` in use.
    pub(crate) fn digest_into(&self, players: &crate::PlayerSlots, hasher: &mut crate::StateHasher) {
        use crate::StateDigest;
        let Self {
            dummy_slot,
            dummy,
            script,
            idle_ticks,
        } = self;
        dummy_slot.digest_into(hasher);
        dummy.digest_into(hasher);
        script.digest_into(hasher);
        idle_ticks[..players.root_count()].digest_into(hasher);
    }
}

crate::digest_fields!(IdleTicks {
    out_of_hits,
    in_control
});

#[cfg(test)]
mod tests {
    use super::*;

    /// Counts `ticks` ticks the same way, and how many refills of each came of them.
    fn count_ticks(idle: &mut IdleTicks, ticks: i32, being_hit: bool, has_control: bool) -> [i32; 2] {
        let mut given = [0; 2];
        for _ in 0..ticks {
            let refills = idle.count(being_hit, has_control);
            given[0] += refills.life as i32;
            given[1] += refills.power as i32;
        }
        given
    }

    #[test]
    fn an_idle_root_player_gets_its_life_and_power_back_after_each_wait() {
        let mut idle = IdleTicks::default();
        assert_eq!(count_ticks(&mut idle, LIFE_REFILL_IDLE_TICKS - 1, false, true), [0, 0]);
        let refills = idle.count(false, true);
        assert!(refills.life && refills.power, "both waits are over on the same tick");
        assert_eq!(
            count_ticks(&mut idle, 3 * LIFE_REFILL_IDLE_TICKS, false, true),
            [3, 3],
            "and again after as many more"
        );
    }

    #[test]
    fn each_wait_starts_again_on_what_breaks_it() {
        let mut idle = IdleTicks::default();
        count_ticks(&mut idle, LIFE_REFILL_IDLE_TICKS - 1, false, true);
        assert_eq!(
            count_ticks(&mut idle, 1, true, false),
            [0, 0],
            "being hit, out of control"
        );
        assert_eq!(idle, IdleTicks::default());
        // Out of control but not hit: only the life's count goes on.
        assert_eq!(count_ticks(&mut idle, LIFE_REFILL_IDLE_TICKS, false, false), [1, 0]);
        // Being hit with control: only the power's count goes on.
        assert_eq!(count_ticks(&mut idle, POWER_REFILL_IDLE_TICKS, true, true), [0, 1]);
    }
}
