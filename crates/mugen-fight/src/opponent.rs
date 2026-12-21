//! Who each player fights, its `P2`, worked out as each tick begins and again as each player
//! runs its states.

use crate::explod::PlayerInSlot;
use crate::fight_tick::FightWorld;
use crate::trigger_answers::WIDTH_OF_240P;

/// The state of a player lying knocked out, who is no one's `P2` once it is down.
const LYING_DOWN_KNOCKED_OUT_STATE: i32 = 5150;
/// How much further an enemy behind a player counts as when its enemies are ordered by distance,
/// so that a player surrounded turns less often: 30 units of the space Ikemen-GO fights in, which
/// is [`WIDTH_OF_240P`] wide in a 4:3 game. Follows Ikemen-GO.
const BEHIND_EXTRA_DISTANCE: f64 = 30.0;

/// [`BEHIND_EXTRA_DISTANCE`] in the game units of a game `game_width` wide: 30 when it is
/// [`WIDTH_OF_240P`] wide, the same share of the screen at any other width.
pub(crate) fn behind_extra_distance(game_width: u32) -> f64 {
    BEHIND_EXTRA_DISTANCE * game_width as f64 / WIDTH_OF_240P
}

/// How far an enemy `ahead` of a player along x counts as when enemies are ordered by distance:
/// as far as it is, and one behind, where `ahead` is below 0, `behind` further.
pub(crate) fn ordering_distance(ahead: f64, behind: f64) -> f64 {
    if ahead < 0.0 {
        behind - ahead
    } else {
        ahead
    }
}

/// A search for the nearest of a player's possible opponents.
///
/// Nothing is measured until there is a second to compare with the first, so that a player with
/// one possible opponent, as in a fight of one against one, measures nothing.
///
/// Follows Ikemen-GO: each one offered is compared with the nearest so far, and of two as near
/// the one offered first stays, as the lower player ID does there.
#[derive(Default)]
struct NearestSearch {
    chosen: Option<usize>,
    /// How far the one chosen is, once measured.
    chosen_distance: Option<f64>,
}

impl NearestSearch {
    /// Offers the player in `slot`, with `distance` to measure how far any player offered is.
    fn offer(&mut self, slot: usize, distance: impl Fn(usize) -> f64) {
        let Some(chosen) = self.chosen else {
            self.chosen = Some(slot);
            return;
        };
        let chosen_distance = *self.chosen_distance.get_or_insert_with(|| distance(chosen));
        let offered_distance = distance(slot);
        if offered_distance < chosen_distance {
            self.chosen = Some(slot);
            self.chosen_distance = Some(offered_distance);
        }
    }
}

impl FightWorld<'_> {
    /// Each player's `P2`, worked out with [`choose_opponent`](Self::choose_opponent), as the tick
    /// begins.
    ///
    /// Follows Ikemen-GO, which works a player's `P2` out again whenever it is asked once anyone
    /// has moved or left: here every player's is worked out as the tick begins, for what comes
    /// before players run, and each player's again just before it runs its states, so that one
    /// running after another has moved reads where that one is now. A helper's is worked out as
    /// it is made.
    pub(crate) fn choose_opponents(&mut self) {
        for slot in 0..self.players.reach() {
            if self.players[slot].in_use {
                self.choose_opponent(slot);
            }
        }
    }

    /// The nearest of the other side's root players and `player` helpers that
    /// [`can_be_opponent`](Self::can_be_opponent) allows. With no one, it has none: its `P2`
    /// triggers answer bottom. What it had before may be kept as the last it fought.
    ///
    /// Follows Ikemen-GO: every one allowed is looked at, in slot order, root players first,
    /// and how near is how far apart their positions are along x,
    /// one behind the player [`behind_extra_distance`] further.
    pub(crate) fn choose_opponent(&mut self, slot: usize) {
        self.remember_last_opponent(slot);
        let side = self.players[slot].side;
        let x = self.players[slot].position.x;
        let forward = self.players[slot].facing.sign() as f64;
        let behind = behind_extra_distance(self.data.game_width);
        let mut search = NearestSearch::default();
        for other in 0..self.players.reach() {
            if self.can_be_opponent(slot, side, other) {
                search.offer(other, |candidate| {
                    let ahead = (self.players[candidate].position.x - x) * forward;
                    ordering_distance(ahead, behind)
                });
            }
        }
        self.players[slot].opponent = search.chosen;
    }

    /// Keeps what `slot` had as its `P2` before as the last it fought, when it is one to keep.
    ///
    /// Follows Ikemen-GO, which remembers every `P2` a player has, root players and `player`
    /// helpers alike, for `facep2` and turning when it has none, as in its win poses. It is
    /// remembered by slot and `ID`, as Ikemen-GO remembers it by `ID`: a `player` helper that has
    /// gone is forgotten, and whoever takes its slot after is not taken for it.
    fn remember_last_opponent(&mut self, slot: usize) {
        let side = self.players[slot].side;
        let player = &self.players[slot];
        let remembered = match player.opponent {
            Some(opponent) => Some(PlayerInSlot::of(self.players, opponent)),
            None => player.last_opponent,
        }
        .filter(|last| {
            last.in_fight(self.players)
                .is_some_and(|other| self.fights_as_a_player_against(side, other))
        });
        self.players[slot].last_opponent = remembered;
    }

    /// Whether the player in `other` is in the fight, on another side than `side`, and fights as
    /// a player does: a root player or a `player` helper.
    fn fights_as_a_player_against(&self, side: usize, other: usize) -> bool {
        let player = &self.players[other];
        player.in_use && player.side != side && player.helper.is_none_or(|helper| helper.is_player_type())
    }

    fn can_be_opponent(&self, slot: usize, side: usize, other: usize) -> bool {
        if other == slot || !self.fights_as_a_player_against(side, other) {
            return false;
        }
        let player = &self.players[other];
        let lying_knocked_out = player.state_number() == LYING_DOWN_KNOCKED_OUT_STATE && player.time() != 0;
        !lying_knocked_out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_enemy_behind_counts_30_units_further_in_a_game_320_wide() {
        let behind = behind_extra_distance(320);
        assert_eq!(behind, 30.0);
        assert_eq!(ordering_distance(-10.0, behind), 40.0);
        assert_eq!(ordering_distance(10.0, behind), 10.0);
    }

    #[test]
    fn the_extra_distance_behind_is_the_same_share_of_a_wider_game() {
        assert_eq!(behind_extra_distance(1280), 120.0);
    }

    #[test]
    fn an_enemy_right_on_a_player_counts_as_ahead() {
        assert_eq!(ordering_distance(0.0, 30.0), 0.0);
    }

    #[test]
    fn of_two_it_is_the_nearer() {
        let distance = |slot: usize| [0.0, 0.0, 100.0, 40.0][slot];
        let mut search = NearestSearch::default();
        search.offer(2, distance);
        search.offer(3, distance);
        assert_eq!(search.chosen, Some(3));
    }

    #[test]
    fn of_three_or_more_it_is_the_nearest_whatever_the_order() {
        let distance = |slot: usize| [0.0, 0.0, 100.0, 40.0, 70.0, 10.0][slot];
        for order in [[2, 3, 4, 5], [5, 4, 3, 2], [4, 2, 5, 3]] {
            let mut search = NearestSearch::default();
            for slot in order {
                search.offer(slot, distance);
            }
            assert_eq!(search.chosen, Some(5), "offered in the order {order:?}");
        }
        let mut search = NearestSearch::default();
        for slot in [2, 4, 3] {
            search.offer(slot, distance);
        }
        assert_eq!(search.chosen, Some(3), "the last nearer than the one before it");
    }

    #[test]
    fn of_two_as_near_it_is_the_one_offered_first() {
        let distance = |slot: usize| [0.0, 0.0, 40.0, 40.0][slot];
        let mut search = NearestSearch::default();
        search.offer(2, distance);
        search.offer(3, distance);
        assert_eq!(search.chosen, Some(2));
    }

    #[test]
    fn of_one_it_measures_nothing() {
        let mut search = NearestSearch::default();
        search.offer(2, |_| unreachable!("one possible opponent needs no distance"));
        assert_eq!(search.chosen, Some(2));
    }
}
