//! [`RunOrder`]: which of a fight's players go before which, as they run their states and as they
//! are drawn.

use std::cmp::Reverse;

use mugen_expressions::MoveType;

use crate::hit_definition::NO_ID;
use crate::{Player, PlayerInSlot, PlayerSlots, MOST_PLAYER_SLOTS};

/// What fills the room for turns past those of the players there are.
const NO_TURN: PlayerInSlot = PlayerInSlot { slot: 0, id: NO_ID };

/// Who runs first on a tick, the greatest first. Follows Ikemen-GO: attackers, then idle root
/// players, the other root players, idle helpers, and the other helpers.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum RunPriority {
    OtherHelper,
    IdleHelper,
    OtherRootPlayer,
    IdleRootPlayer,
    Attacker,
}

impl RunPriority {
    fn of(player: &Player) -> Self {
        match (player.move_type(), player.helper.is_some()) {
            (MoveType::Attack, _) => Self::Attacker,
            (MoveType::Idle, false) => Self::IdleRootPlayer,
            (_, false) => Self::OtherRootPlayer,
            (MoveType::Idle, true) => Self::IdleHelper,
            (_, true) => Self::OtherHelper,
        }
    }
}

/// Players in the order they run their states in: attackers, then idle root players, the other
/// root players, idle helpers and the other helpers, the lower `ID` first among equals. Follows
/// Ikemen-GO, which draws players in this order too. It lives on the stack.
#[derive(Clone, Copy, Debug)]
pub struct RunOrder {
    turns: [PlayerInSlot; MOST_PLAYER_SLOTS],
    count: usize,
}

impl RunOrder {
    /// The order of every player in the fight, as they are now.
    pub fn of_everyone(players: &PlayerSlots) -> Self {
        Self::of_those(players, |slot| players[slot].in_use)
    }

    /// The order of the players whose slots `runs` picks, as they are now.
    pub(crate) fn of_those(players: &PlayerSlots, runs: impl Fn(usize) -> bool) -> Self {
        let mut order = Self {
            turns: [NO_TURN; MOST_PLAYER_SLOTS],
            count: 0,
        };
        for slot in (0..players.reach()).filter(|&slot| runs(slot)) {
            order.turns[order.count] = PlayerInSlot::of(players, slot);
            order.count += 1;
        }
        order.turns[..order.count]
            .sort_unstable_by_key(|turn| (Reverse(RunPriority::of(&players[turn.slot])), turn.id));
        order
    }

    /// The players, the first to run first.
    pub fn turns(&self) -> &[PlayerInSlot] {
        &self.turns[..self.count]
    }
}

#[cfg(test)]
mod tests {
    use mugen_expressions::cell;

    use super::*;

    fn with_move_type(move_type: MoveType) -> Player {
        let mut player = Player::default();
        player.cells[cell::MOVE_TYPE] = cell::move_type_number(move_type);
        player
    }

    #[test]
    fn attackers_run_first_then_idle_root_players_then_the_other_root_players() {
        let attacker = RunPriority::of(&with_move_type(MoveType::Attack));
        let idle = RunPriority::of(&with_move_type(MoveType::Idle));
        let hit = RunPriority::of(&with_move_type(MoveType::BeingHit));
        assert_eq!(attacker, RunPriority::Attacker);
        assert_eq!(idle, RunPriority::IdleRootPlayer);
        assert_eq!(hit, RunPriority::OtherRootPlayer);
        assert!(attacker > idle && idle > hit);
    }

    #[test]
    fn root_players_run_before_helpers_that_dont_attack() {
        assert!(RunPriority::OtherRootPlayer > RunPriority::IdleHelper);
        assert!(RunPriority::IdleHelper > RunPriority::OtherHelper);
    }
}
