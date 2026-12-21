//! What of a player's side can hit on a tick, and where, counted from where the player stood.
//!
//! The boxes are read from the players and their characters' tables, as a hit check reads
//! them, and never from what the last check found.

use mugen_animations::CollisionBox;
use mugen_characters::Extent;
use mugen_geometry::GameVector;

use mugen_fight::{FightData, FightState, Player};

/// Where a player stood and which way it faced as it set about something: what everything it
/// then does is counted from, as if it had faced right.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Standpoint {
    position: GameVector,
    facing_left: bool,
}

impl Standpoint {
    pub fn of(player: &Player) -> Self {
        Self {
            position: player.position,
            facing_left: player.facing.is_left(),
        }
    }

    /// How far forward of it `x` is, in game units. Behind it is negative.
    pub fn forward_to(&self, x: f64) -> f64 {
        if self.facing_left {
            self.position.x - x
        } else {
            x - self.position.x
        }
    }

    /// How high above it `y` is, in game units.
    pub fn height_to(&self, y: f64) -> f64 {
        self.position.y - y
    }

    /// Around `bounds`, which count from `origin` and face right, for something that faces
    /// left or right, as it is from here.
    pub fn extent_of(&self, origin: GameVector, bounds: CollisionBox, facing_left: bool) -> Extent {
        let (near, far) = if facing_left {
            (-bounds.bottom_right.x, -bounds.top_left.x)
        } else {
            (bounds.top_left.x, bounds.bottom_right.x)
        };
        let one_edge = self.forward_to(origin.x + near as f64);
        let other_edge = self.forward_to(origin.x + far as f64);
        Extent {
            back: one_edge.min(other_edge) as i32,
            front: one_edge.max(other_edge) as i32,
            top: (origin.y + bounds.top_left.y as f64 - self.position.y) as i32,
            bottom: (origin.y + bounds.bottom_right.y as f64 - self.position.y) as i32,
        }
    }
}

/// What can hit on one tick: around the attack boxes of the player itself, and around those of
/// what it sent out.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct HostileBoxes {
    pub body: Option<Extent>,
    pub sent: Option<Extent>,
}

impl HostileBoxes {
    pub fn any(&self) -> bool {
        self.body.is_some() || self.sent.is_some()
    }
}

/// Whether `player`'s attack can hit on this tick, before where its boxes are, as the fight
/// lets it: one that is still on and isn't a reversal, while its player isn't idle. A state
/// that keeps its `HitDef` on but makes its player idle hits nothing, whatever its boxes touch.
pub(crate) fn attacks(player: &Player) -> bool {
    player.attack_that_can_hit().is_some()
}

/// What of the side of the root player in `slot` can hit on this tick, counted from `from`:
/// the player's own attack boxes while its attack is on, those of its helpers whose attacks
/// are, and those of its side's projectiles in flight.
pub(crate) fn hostile_boxes(state: &FightState, data: &FightData, slot: usize, from: Standpoint) -> HostileBoxes {
    let side = state.players[slot].side;
    let mut found = HostileBoxes::default();
    let join = |kept: &mut Option<Extent>, extent: Extent| {
        *kept = Some(kept.map_or(extent, |kept| kept.around(extent)));
    };
    for at in state.players.in_use() {
        let player = &state.players[at];
        if player.side != side {
            continue;
        }
        for projectile in player.projectiles.iter().filter(|projectile| projectile.is_live()) {
            let boxes = &data.characters.get(projectile.animation_owner).collision;
            let element = boxes.element(projectile.boxes_from + projectile.animation.element() as u32);
            if element.has_attack() {
                let extent = from.extent_of(projectile.position, element.attack_bounds, projectile.facing.is_left());
                join(&mut found.sent, extent);
            }
        }
        let boxes = &data.characters.get(player.animation_owner).collision;
        let element = boxes.element(player.boxes_from + player.animation.element() as u32);
        if !(attacks(player) && element.has_attack()) {
            continue;
        }
        let origin = player.position + player.draw_offset;
        let extent = from.extent_of(origin, element.attack_bounds, player.facing.is_left());
        if at == slot {
            join(&mut found.body, extent);
        } else {
            join(&mut found.sent, extent);
        }
    }
    found
}

/// Whether `player` shows something that can be hit on this tick.
pub(crate) fn shows_a_body(data: &FightData, player: &Player) -> bool {
    let boxes = &data.characters.get(player.animation_owner).collision;
    boxes
        .element(player.boxes_from + player.animation.element() as u32)
        .has_hurt()
}
