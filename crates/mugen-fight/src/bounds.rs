//! Keeping players on the stage and on the screen.

use mugen_expressions::{cell, StateType};

use mugen_stages::Camera;

use crate::fight_tick::FightWorld;
use crate::player::character_draw_offset;
use crate::player_push::body_reach;
use crate::FightData;

/// What the body forms of `FrontEdgeDist` and `BackEdgeDist` also take off, in game units, for a
/// player in the air and for one lying down. Follows Ikemen-GO, which keeps this for characters
/// written for M.U.G.E.N.
const BODY_EXTRA_IN_THE_AIR: f64 = 0.5;
const BODY_EXTRA_LYING_DOWN: f64 = 1.0;

/// How far left and right a player can go on the screen with `camera`: `screenleft` in from the
/// screen's left edge and `screenright` in from its right edge, as they are now. Margins wider
/// than the screen meet in the middle, so neither side wins. Follows Ikemen-GO: the edges are
/// where the camera is, not where it is going, and widths are never rounded.
pub fn screen_limits(data: &FightData, camera: &Camera) -> (f32, f32) {
    let scale = data.stage_scale();
    let margin_left = scale.length_to_game(data.stage.screen_left as f64) as f32;
    let margin_right = scale.length_to_game(data.stage.screen_right as f64) as f32;
    let left = camera.left + margin_left;
    let right = camera.right - margin_right;
    if left > right {
        let middle = (left + right) * 0.5;
        (middle, middle)
    } else {
        (left, right)
    }
}

impl FightWorld<'_> {
    /// Adds `draw.offset`, in the coordinates of the state it is running, to what `Offset`
    /// may have said.
    pub(crate) fn apply_draw_offset(&mut self, slot: usize) {
        let character = self.character_of(slot);
        let owner = self.players[slot].state_owner;
        let scale = self.data.characters[owner].local_scale_in(self.data.game_width);
        let player = &mut self.players[slot];
        player.draw_offset += character_draw_offset(character, player.facing, scale);
        player.draw_offset_has_size = true;
    }

    /// `leftbound` and `rightbound`. Velocity stays, so a walker keeps pressing on.
    pub(crate) fn hold_on_stage(&mut self, slot: usize) {
        let player = &mut self.players[slot];
        // Whatever its `mugenversion`.
        if !player.stays_on_screen {
            return;
        }
        let stage = self.data.stage;
        let scale = self.data.stage_scale();
        let left = scale.length_to_game(stage.left_bound as f64);
        let right = scale.length_to_game(stage.right_bound as f64);
        if left > player.position.x {
            player.position.x = left;
        }
        if right < player.position.x {
            player.position.x = right;
        }
    }

    /// `screenleft` and `screenright`, for a player that stays on the screen: it is held within
    /// its room on the screen, as [`held_within`] holds it. Velocity stays, as on the stage.
    pub(crate) fn hold_on_screen(&mut self, slot: usize) {
        if !self.players[slot].stays_on_screen {
            return;
        }
        let (least, most) = self.screen_room(slot);
        let player = &mut self.players[slot];
        player.position.x = held_within(player.position.x, least, most);
    }

    /// The least and the most `slot`'s x can be on the screen: the screen limits less the `Width`
    /// edge widths, the front one on the side it faces and the back one behind it. Its size
    /// doesn't count. Follows Ikemen-GO: nothing is rounded.
    pub(crate) fn screen_room(&self, slot: usize) -> (f64, f64) {
        let (left, right) = self.screen_limits();
        let player = &self.players[slot];
        let scale = self.scale_of(slot);
        let front = player.width.edge_front as f64 * scale;
        let back = player.width.edge_back as f64 * scale;
        let (left_margin, right_margin) = if player.facing.is_left() {
            (front, back)
        } else {
            (back, front)
        };
        (left as f64 + left_margin, right as f64 - right_margin)
    }

    pub(crate) fn hold_all_on_screen(&mut self) {
        for slot in 0..self.players.reach() {
            if self.players[slot].in_use {
                self.hold_on_screen(slot);
            }
        }
    }

    /// How far left and right a player can go on the screen now, from where the camera is.
    pub(crate) fn screen_limits(&self) -> (f32, f32) {
        screen_limits(self.data, self.camera)
    }

    /// `FrontEdgeDist`, `BackEdgeDist` and their body forms: how far `slot` is from the bound
    /// in front of it or behind it, in game units. The plain forms go from its axis to the screen
    /// limit on that side; the body forms take off the `Width` edge width of that side too, and a
    /// little more in the air and lying down. Follows Ikemen-GO: nothing is rounded.
    pub(crate) fn edge_distance(&self, slot: usize, body: bool, front: bool) -> f64 {
        let (left, right) = self.screen_limits();
        let player = &self.players[slot];
        let x = player.position.x;
        // The front of a player looking right is on the right, its back on the left.
        let towards_the_right = front != player.facing.is_left();
        let distance = if towards_the_right {
            right as f64 - x
        } else {
            x - left as f64
        };
        if !body {
            return distance;
        }
        let edge = if front {
            player.width.edge_front
        } else {
            player.width.edge_back
        };
        let extra = match player.state_type() {
            StateType::Air => BODY_EXTRA_IN_THE_AIR,
            StateType::LyingDown => BODY_EXTRA_LYING_DOWN,
            StateType::Standing | StateType::Crouching => 0.0,
        };
        distance - edge as f64 * self.scale_of(slot) - extra
    }

    /// `P2BodyDist X` from `slot` to the player in `opponent_slot`, in game units, as the states
    /// `slot` runs read it (see [`distance_as_read`]).
    pub(crate) fn body_distance_x_to(&self, slot: usize, opponent_slot: usize) -> f64 {
        let distance = body_distance_x(
            &self.players[slot],
            self.scale_of(slot),
            &self.players[opponent_slot],
            self.scale_of(opponent_slot),
        );
        self.distance_read_by(slot, distance)
    }

    /// `distance`, in game units, as the states `slot` runs read it (see [`distance_as_read`]).
    pub(crate) fn distance_read_by(&self, slot: usize, distance: f64) -> f64 {
        let older_rules = self.data.characters[self.players[slot].state_owner].plays_by_older_rules();
        distance_as_read(distance, self.running_scale(slot), older_rules)
    }

    /// `StateType` answers come from a cell, which a state's entry writes.
    pub(crate) fn set_state_type_cell(&mut self, slot: usize, value: mugen_expressions::StateType) {
        self.players[slot].cells[cell::STATE_TYPE] = cell::state_type_number(value);
    }
}

/// `P2BodyDist X` from `player` to `opponent`, their characters' game units per unit of their
/// own coordinates being `scale` and `scale_of_opponent`: see
/// [`FightWorld::body_distance_x_to`].
///
/// It goes from the front of `player`'s body to the edge of `opponent`'s that is towards it,
/// along where `player` faces. Which edge that is depends on where the opponent is and the way it
/// looks; at the same place it counts as in front. Follows Ikemen-GO: nothing is rounded here;
/// what older characters read of it is cut by [`FightWorld::body_distance_x_to`].
pub fn body_distance_x(player: &crate::Player, scale: f64, opponent: &crate::Player, scale_of_opponent: f64) -> f64 {
    let ahead = (opponent.position.x - player.position.x) * player.facing.sign() as f64;
    let in_front = ahead >= 0.0;
    let own_front = body_reach(player, scale).front;
    let reach = body_reach(opponent, scale_of_opponent);
    // In front and looking back at the player, or behind and looking the same way, the opponent
    // shows it its front.
    let shows_its_front = in_front == (player.facing != opponent.facing);
    let near_side = if shows_its_front { reach.front } else { reach.back };
    let near_edge = if in_front { ahead - near_side } else { ahead + near_side };
    near_edge - own_front
}

/// `distance`, in game units, as the states of a character read it, a unit of those states
/// being worth `scale` game units. Follows Ikemen-GO: for states that play by the rules older
/// than 1.0 (`older_rules`), it is cut toward zero to a whole number of their units; for any
/// other, nothing is rounded.
fn distance_as_read(distance: f64, scale: f64, older_rules: bool) -> f64 {
    if older_rules {
        (distance / scale).trunc() * scale
    } else {
        distance
    }
}

/// `x` held from `least` to `most`: below `least` it is `least`, else above `most` it is `most`.
/// So when wide `Width` edges leave less than no room, `least` wins. Follows Ikemen-GO.
fn held_within(x: f64, least: f64, most: f64) -> f64 {
    if x < least {
        least
    } else if x > most {
        most
    } else {
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Facing, Player};

    #[test]
    fn a_player_is_held_within_its_room_and_the_least_wins_when_there_is_none() {
        assert_eq!(held_within(-200.0, -150.0, 150.0), -150.0);
        assert_eq!(held_within(200.0, -150.0, 150.0), 150.0);
        assert_eq!(held_within(20.0, -150.0, 150.0), 20.0);
        // Edges wider than the screen: the least is past the most.
        assert_eq!(held_within(-30.0, 10.0, -10.0), 10.0);
        assert_eq!(held_within(30.0, 10.0, -10.0), -10.0);
        assert_eq!(held_within(0.0, 10.0, -10.0), 10.0);
    }

    fn standing_at(x: f64, facing: Facing) -> Player {
        let mut player = Player::with_life(1000);
        player.position.x = x;
        player.set_facing(facing);
        player.size.ground_back = 15;
        player.size.ground_front = 16;
        player
    }

    #[test]
    fn facing_each_other_it_goes_from_front_to_front() {
        let player = standing_at(0.0, Facing::Right);
        let opponent = standing_at(100.0, Facing::Left);
        assert_eq!(body_distance_x(&player, 1.0, &opponent, 1.0), 68.0);
        assert_eq!(body_distance_x(&opponent, 1.0, &player, 1.0), 68.0);
        assert_eq!(
            body_distance_x(&player, 1.0, &opponent, 0.5),
            76.0,
            "each in its own units"
        );
    }

    #[test]
    fn an_opponent_looking_away_shows_its_back() {
        let player = standing_at(0.0, Facing::Right);
        let opponent = standing_at(100.0, Facing::Right);
        assert_eq!(body_distance_x(&player, 1.0, &opponent, 1.0), 100.0 - 16.0 - 15.0);
    }

    #[test]
    fn behind_it_counts_back_from_the_front_to_the_near_edge() {
        let player = standing_at(0.0, Facing::Right);
        let following = standing_at(-100.0, Facing::Right);
        assert_eq!(body_distance_x(&player, 1.0, &following, 1.0), -100.0 + 16.0 - 16.0);
        let leaving = standing_at(-100.0, Facing::Left);
        assert_eq!(body_distance_x(&player, 1.0, &leaving, 1.0), -100.0 + 15.0 - 16.0);
    }

    #[test]
    fn older_states_read_a_distance_cut_toward_zero_in_their_own_units() {
        assert_eq!(distance_as_read(67.75, 1.0, true), 67.0);
        assert_eq!(distance_as_read(-67.75, 1.0, true), -67.0, "toward zero, not down");
        assert_eq!(distance_as_read(0.5, 1.0, true), 0.0);
        // Two game units to one of theirs: 33.875 of their own is 33, 66 game units.
        assert_eq!(distance_as_read(67.75, 2.0, true), 66.0);
        assert_eq!(distance_as_read(-67.75, 2.0, true), -66.0);
        assert_eq!(distance_as_read(68.0, 2.0, true), 68.0, "a whole distance stays");
    }

    #[test]
    fn newer_states_read_a_distance_as_it_is() {
        assert_eq!(distance_as_read(67.75, 1.0, false), 67.75);
        assert_eq!(distance_as_read(-0.5, 2.0, false), -0.5);
    }

    #[test]
    fn at_the_same_place_what_faces_the_player_counts_and_width_adds_to_the_front() {
        let mut player = standing_at(0.0, Facing::Right);
        let opponent = standing_at(0.0, Facing::Left);
        assert_eq!(body_distance_x(&player, 1.0, &opponent, 1.0), -32.0);
        player.width.player_front = 10;
        assert_eq!(
            body_distance_x(&player, 1.0, &standing_at(100.0, Facing::Left), 1.0),
            58.0
        );
    }
}
