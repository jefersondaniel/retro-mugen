//! Two players can't stand in the same place: what `PlayerPush` is about.
//!
//! Follows Ikemen-GO: two players push when their bodies, the boxes their sizes make, overlap
//! across and touch up and down, and some `Clsn2` box of one touches one of the other's. Each then
//! moves half of what the bodies overlap by across, away from the other. Nothing is rounded.

use mugen_animations::CollisionBox;
use mugen_expressions::{MoveType, StateType};
use mugen_geometry::GameVector;

use crate::fight_tick::FightWorld;
use crate::{Player, MOST_PLAYER_SLOTS};

/// What each of two players moves of what their bodies overlap by. Follows Ikemen-GO, whose
/// weights and push factors are its own and, left as they are, give each half.
const SHARE_OF_THE_OVERLAP: f64 = 0.5;
/// How much less than its share a player moves, in game units, for it to count as held back by
/// a bound. Follows Ikemen-GO.
const HELD_BACK_TOLERANCE: f64 = 0.0001;
/// How close along x, in game units, two players are to count as at the same place. Follows
/// Ikemen-GO.
const SAME_PLACE: f64 = 0.0001;

/// How far a body reaches from its axis, behind and in front, in game units.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct BodyReach {
    pub back: f64,
    pub front: f64,
}

/// `player`'s reach behind and in front: its size's `ground.back` and `ground.front`, or in the
/// air `air.back` and `air.front`, plus what `Width` says of its player width, `scale` game units
/// each. Follows Ikemen-GO: nothing is rounded, and a body whose back passes its front is turned
/// the right way round.
pub(crate) fn body_reach(player: &Player, scale: f64) -> BodyReach {
    let size = player.size.body(player.state_type() == StateType::Air);
    // Where its back and its front are from its axis, along where it faces.
    let back = -(size.back + player.width.player_back) as f64 * scale;
    let front = (size.front + player.width.player_front) as f64 * scale;
    BodyReach {
        back: -back.min(front),
        front: back.max(front),
    }
}

/// A box placed on the stage, in game units.
#[derive(Clone, Copy, PartialEq, Debug)]
struct PlacedBox {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl PlacedBox {
    /// One of a player's boxes, in game units from where it counts, turned the way the player
    /// faces and placed at `origin`. Follows Ikemen-GO: nothing is cut to whole units.
    fn placed(found: CollisionBox, facing_left: bool, origin: GameVector) -> Self {
        let (left, right) = if facing_left {
            (-found.bottom_right.x, -found.top_left.x)
        } else {
            (found.top_left.x, found.bottom_right.x)
        };
        Self {
            left: origin.x + left as f64,
            top: origin.y + found.top_left.y as f64,
            right: origin.x + right as f64,
            bottom: origin.y + found.bottom_right.y as f64,
        }
    }

    /// The body `player` has, `scale` game units per unit of its size: from its reach behind to
    /// its reach in front, and from its height above its feet down to its feet, whatever it is
    /// doing. Follows Ikemen-GO, for characters written for M.U.G.E.N.
    fn body_of(player: &Player, scale: f64) -> Self {
        let reach = body_reach(player, scale);
        let (left, right) = if player.facing.is_left() {
            (-reach.front, reach.back)
        } else {
            (-reach.back, reach.front)
        };
        let feet = player.position.y;
        let head = feet - player.size.height as f64 * scale;
        Self {
            left: player.position.x + left,
            top: head.min(feet),
            right: player.position.x + right,
            bottom: head.max(feet),
        }
    }

    /// How far it overlaps `other` across.
    fn overlap_across(&self, other: &Self) -> f64 {
        span_overlap(self.left, self.right, other.left, other.right)
    }

    /// How far it overlaps `other` up and down.
    fn overlap_up_and_down(&self, other: &Self) -> f64 {
        span_overlap(self.top, self.bottom, other.top, other.bottom)
    }

    /// Whether it overlaps or touches `other`.
    fn touches(&self, other: &Self) -> bool {
        self.overlap_across(other) >= 0.0 && self.overlap_up_and_down(other) >= 0.0
    }
}

/// How far the span from `low` to `high` overlaps the one from `other_low` to `other_high`:
/// negative when they are apart, 0 when they touch. Follows Ikemen-GO: a span of no length that
/// lies in the other overlaps it by how far it is in from the other's nearer end.
fn span_overlap(low: f64, high: f64, other_low: f64, other_high: f64) -> f64 {
    let overlap = high.min(other_high) - low.max(other_low);
    if overlap == 0.0 && (low == high || other_low == other_high) {
        let half_lengths = (high - low + other_high - other_low) * 0.5;
        let between_middles = ((low + high) - (other_low + other_high)).abs() * 0.5;
        half_lengths - between_middles
    } else {
        overlap
    }
}

/// Which side is on the left at the same place. Follows Ikemen-GO: one gives way, pushed back
/// along where it faces. That is one being hit when the other isn't; else one not attacking when
/// the other is; else the lower one, and the first when they are level.
fn second_is_on_the_left(first: &Player, second: &Player) -> bool {
    let first_hit = first.move_type() == MoveType::BeingHit;
    let second_hit = second.move_type() == MoveType::BeingHit;
    let first_attacks = first.move_type() == MoveType::Attack;
    let second_attacks = second.move_type() == MoveType::Attack;
    let first_gives_way = if first_hit != second_hit {
        first_hit
    } else if first_attacks != second_attacks {
        second_attacks
    } else {
        // Up is less: the first is lower, or level.
        first.position.y >= second.position.y
    };
    if first_gives_way {
        // Pushed back, the first goes left when it looks right, so the second is on its right.
        first.facing.is_left()
    } else {
        !second.facing.is_left()
    }
}

impl FightWorld<'_> {
    /// Pushes players of opposing sides apart when they touch: root
    /// players and helpers alike, as long as both push this tick. A root player and a `player`
    /// helper push unless they say otherwise, a normal helper only on a tick its `PlayerPush`
    /// says so. Both move half of what they overlap by.
    /// Each stays within the stage and the screen. When one of them is held back by a bound and
    /// the other isn't, the other moves the rest, so that they end apart.
    ///
    /// Follows Ikemen-GO: each pair of enemies is taken once, partners never, from where the pairs
    /// before it left them, the player made first with each made after it. Ikemen-GO orders the
    /// pairs by what their players attack with and by the order they run in, and by `ID` among
    /// equals; here the `ID` alone orders them, so the order is the same on every tick.
    pub(crate) fn push_players(&mut self) {
        let mut order = [0; MOST_PLAYER_SLOTS];
        let mut count = 0;
        for slot in 0..self.players.reach() {
            if self.pushes_this_tick(slot) {
                order[count] = slot;
                count += 1;
            }
        }
        let order = &mut order[..count];
        let players = &*self.players;
        order.sort_unstable_by_key(|slot| players[*slot].id());
        for (index, &first) in order.iter().enumerate() {
            for &second in &order[index + 1..] {
                if self.players[first].side != self.players[second].side {
                    self.push_pair(first, second);
                }
            }
        }
    }

    /// Whether the player in `slot` is in the fight and pushes others on this tick.
    fn pushes_this_tick(&self, slot: usize) -> bool {
        let player = &self.players[slot];
        player.in_use && player.pushes_players
    }

    fn push_pair(&mut self, first: usize, second: usize) {
        let Some(overlap) = self.bodies_overlap(first, second) else {
            return;
        };
        if self.bodies_touch(first, second) {
            self.push_apart(first, second, overlap);
        }
    }

    /// How far the bodies of the players in `first_slot` and `second_slot` overlap across, when
    /// they overlap across and touch up and down: a player jumping higher than the other is
    /// tall passes over it. Follows Ikemen-GO: bodies that only touch across don't push.
    fn bodies_overlap(&self, first_slot: usize, second_slot: usize) -> Option<f64> {
        let first = PlacedBox::body_of(&self.players[first_slot], self.scale_of(first_slot));
        let second = PlacedBox::body_of(&self.players[second_slot], self.scale_of(second_slot));
        let across = first.overlap_across(&second);
        (across > 0.0 && first.overlap_up_and_down(&second) >= 0.0).then_some(across)
    }

    /// Whether any `Clsn2` box of the frames the players in `first_slot` and `second_slot` show
    /// overlaps or touches. Their boxes count from where they are drawn: their positions and
    /// draw offsets. A player showing no `Clsn2` touches nobody.
    fn bodies_touch(&self, first_slot: usize, second_slot: usize) -> bool {
        let first = &self.players[first_slot];
        let second = &self.players[second_slot];
        let second_boxes = self.hurt_boxes(second);
        let first_origin = first.position + first.draw_offset;
        let second_origin = second.position + second.draw_offset;
        self.hurt_boxes(first).iter().any(|first_box| {
            let placed = PlacedBox::placed(*first_box, first.facing.is_left(), first_origin);
            second_boxes.iter().any(|second_box| {
                placed.touches(&PlacedBox::placed(*second_box, second.facing.is_left(), second_origin))
            })
        })
    }

    /// The `Clsn2` boxes of the element `player` shows, in game units.
    fn hurt_boxes(&self, player: &Player) -> &[CollisionBox] {
        let table = &self.data.characters.get(player.animation_owner).collision;
        let element = table.element(player.boxes_from + player.animation.element() as u32);
        table.hurt_boxes(element)
    }

    /// Each moves half of `overlap` away from the other and is held within the screen and the
    /// stage. Follows Ikemen-GO: when one of them couldn't move all of its half for a bound and
    /// the other could, the other then moves on the same way, until it has moved all of
    /// `overlap`, and is held again.
    fn push_apart(&mut self, first_slot: usize, second_slot: usize, overlap: f64) {
        let first_x = self.players[first_slot].position.x;
        let second_x = self.players[second_slot].position.x;
        let second_on_the_left = if (second_x - first_x).abs() < SAME_PLACE {
            second_is_on_the_left(&self.players[first_slot], &self.players[second_slot])
        } else {
            second_x < first_x
        };
        let share = overlap * SHARE_OF_THE_OVERLAP;
        let first_way = if second_on_the_left { 1.0 } else { -1.0 };
        self.players[first_slot].position.x += share * first_way;
        self.players[second_slot].position.x -= share * first_way;
        self.hold(first_slot);
        self.hold(second_slot);
        let first_moved = (self.players[first_slot].position.x - first_x).abs();
        let second_moved = (self.players[second_slot].position.x - second_x).abs();
        let first_held_back = first_moved + HELD_BACK_TOLERANCE < share;
        let second_held_back = second_moved + HELD_BACK_TOLERANCE < share;
        if first_held_back && !second_held_back {
            self.move_the_rest(second_slot, second_x, overlap - second_moved);
        } else if second_held_back && !first_held_back {
            self.move_the_rest(first_slot, first_x, overlap - first_moved);
        }
    }

    /// Moves the player in `slot`, which was at `started_at` along x before the push, `rest`
    /// further the way the push moved it, and holds it again.
    fn move_the_rest(&mut self, slot: usize, started_at: f64, rest: f64) {
        if rest <= 0.0 {
            return;
        }
        let player = &mut self.players[slot];
        let moved = player.position.x - started_at;
        if moved != 0.0 {
            player.position.x += rest.copysign(moved);
        }
        self.hold(slot);
    }

    /// Keeps a player within the screen limits, then within the stage bounds, so the stage
    /// bound wins where they disagree. Follows Ikemen-GO.
    fn hold(&mut self, slot: usize) {
        self.hold_on_screen(slot);
        self.hold_on_stage(slot);
    }
}

#[cfg(test)]
mod tests {
    use mugen_expressions::cell;
    use mugen_geometry::IVec2;

    use super::*;
    use crate::Facing;

    fn boxed(left: i32, top: i32, right: i32, bottom: i32) -> CollisionBox {
        CollisionBox::between(IVec2::new(left, top), IVec2::new(right, bottom))
    }

    fn standing_at(x: f64, facing: Facing) -> Player {
        let mut player = Player::with_life(1000);
        player.position.x = x;
        player.set_facing(facing);
        player.size.ground_back = 15;
        player.size.ground_front = 16;
        player.size.air_back = 12;
        player.size.air_front = 12;
        player.size.height = 60;
        player
    }

    fn doing(mut player: Player, move_type: MoveType) -> Player {
        player.cells[cell::MOVE_TYPE] = cell::move_type_number(move_type);
        player
    }

    #[test]
    fn spans_that_only_touch_overlap_by_nothing_and_apart_by_less() {
        assert_eq!(span_overlap(0.0, 10.0, 10.0, 20.0), 0.0);
        assert_eq!(span_overlap(0.0, 10.0, 12.0, 20.0), -2.0);
        assert_eq!(span_overlap(0.0, 10.0, 4.0, 20.0), 6.0);
        assert_eq!(span_overlap(0.0, 10.0, 2.0, 4.0), 2.0, "one inside the other");
    }

    #[test]
    fn a_span_of_no_length_inside_another_overlaps_it_by_how_far_it_is_in() {
        assert_eq!(span_overlap(3.0, 3.0, 0.0, 10.0), 3.0);
        assert_eq!(span_overlap(0.0, 10.0, 8.0, 8.0), 2.0);
        assert_eq!(span_overlap(0.0, 10.0, 10.0, 10.0), 0.0, "at its end it only touches");
        assert!(span_overlap(0.0, 10.0, 11.0, 11.0) < 0.0);
    }

    #[test]
    fn a_box_turns_with_its_player_and_keeps_its_fractions() {
        let found = boxed(-10, -50, 20, 0);
        let right = PlacedBox::placed(found, false, GameVector::new(0.5, -1.0));
        assert_eq!(
            (right.left, right.right, right.top, right.bottom),
            (-9.5, 20.5, -51.0, -1.0)
        );
        let left = PlacedBox::placed(found, true, GameVector::new(0.5, -1.0));
        assert_eq!((left.left, left.right), (-19.5, 10.5));
    }

    #[test]
    fn boxes_that_touch_at_an_edge_touch() {
        let first = PlacedBox::placed(boxed(0, -10, 10, 0), false, GameVector::ZERO);
        let touching = PlacedBox::placed(boxed(0, -10, 10, 0), false, GameVector::new(10.0, 0.0));
        let apart = PlacedBox::placed(boxed(0, -10, 10, 0), false, GameVector::new(10.5, 0.0));
        assert!(first.touches(&touching));
        assert!(!first.touches(&apart));
    }

    #[test]
    fn a_body_reaches_its_size_and_width_unrounded_and_the_air_has_its_own() {
        let mut player = standing_at(0.0, Facing::Right);
        player.width.player_front = 3;
        player.width.player_back = 1;
        assert_eq!(
            body_reach(&player, 1.5),
            BodyReach {
                back: 24.0,
                front: 28.5
            }
        );
        player.cells[cell::STATE_TYPE] = cell::state_type_number(StateType::Air);
        assert_eq!(
            body_reach(&player, 1.0),
            BodyReach {
                back: 13.0,
                front: 15.0
            }
        );
    }

    #[test]
    fn a_body_whose_back_passes_its_front_is_turned_round() {
        let mut player = standing_at(0.0, Facing::Right);
        player.width.player_front = -40;
        assert_eq!(
            body_reach(&player, 1.0),
            BodyReach {
                back: 24.0,
                front: -15.0
            }
        );
    }

    #[test]
    fn a_body_stands_from_its_height_to_its_feet_and_turns_with_its_player() {
        let player = standing_at(100.0, Facing::Left);
        let body = PlacedBox::body_of(&player, 2.0);
        assert_eq!((body.left, body.right), (68.0, 130.0));
        assert_eq!((body.top, body.bottom), (-120.0, 0.0));
    }

    #[test]
    fn a_body_in_the_air_keeps_its_standing_height() {
        let mut player = standing_at(0.0, Facing::Right);
        player.position.y = -100.0;
        player.cells[cell::STATE_TYPE] = cell::state_type_number(StateType::Air);
        let body = PlacedBox::body_of(&player, 1.0);
        assert_eq!((body.left, body.right), (-12.0, 12.0));
        assert_eq!((body.top, body.bottom), (-160.0, -100.0));
    }

    #[test]
    fn at_the_same_place_one_being_hit_gives_way_backwards() {
        let hit = doing(standing_at(0.0, Facing::Right), MoveType::BeingHit);
        let other = standing_at(0.0, Facing::Left);
        assert!(!second_is_on_the_left(&hit, &other), "the first goes back, to the left");
        assert!(second_is_on_the_left(&other, &hit), "the second goes back, to the left");
    }

    #[test]
    fn at_the_same_place_one_not_attacking_gives_way_to_one_attacking() {
        let attacker = doing(standing_at(0.0, Facing::Left), MoveType::Attack);
        let other = standing_at(0.0, Facing::Left);
        assert!(
            !second_is_on_the_left(&attacker, &other),
            "the second goes back, to the right"
        );
        assert!(
            second_is_on_the_left(&other, &attacker),
            "the first goes back, to the right"
        );
    }

    #[test]
    fn at_the_same_place_the_lower_gives_way_and_the_first_when_level() {
        let first = standing_at(0.0, Facing::Right);
        let mut second = standing_at(0.0, Facing::Left);
        assert!(
            !second_is_on_the_left(&first, &second),
            "level: the first goes back, to the left"
        );
        second.position.y = -20.0;
        assert!(
            !second_is_on_the_left(&first, &second),
            "the second is higher: the first goes back"
        );
        let mut higher = standing_at(0.0, Facing::Right);
        higher.position.y = -20.0;
        let lower = standing_at(0.0, Facing::Right);
        assert!(
            second_is_on_the_left(&higher, &lower),
            "the lower second goes back, to the left"
        );
    }
}
