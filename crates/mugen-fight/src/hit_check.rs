//! [`HitCheck`]: which boxes touch on a tick, found the way that holds up with many attackers.
//!
//! Each tick places every player's boxes once: the box around what can hit, widened by one unit
//! each way, and the box around what can be hit, into flat arrays. Pairs are tested on those, and
//! only pairs whose boxes around touch test their boxes. Measured on a Cortex-A7,
//! two Cortex-A53 phones and Chrome on both, against testing pairs straight from each
//! element, sorting along x and arrays per team, from 2 to 128 entities.

use mugen_animations::{CollisionBox, CollisionTable, ElementBoxes};
use mugen_geometry::{GameVector, IVec2};
use mugen_states::AffectedTeam;

use crate::{FightCharacters, Player, Projectile};

/// How far the boxes around are widened each way, so that they never leave out a pair the exact
/// test takes.
const SLACK: f64 = 1.0;

/// A player's or a projectile's boxes around, placed where it is this tick.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Placed {
    /// Which player, or where the projectile is among those placed.
    entity: u32,
    team: i32,
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl Placed {
    fn new(entity: usize, team: i32, origin: GameVector, bounds: CollisionBox, slack: f64) -> Self {
        Self {
            entity: entity as u32,
            team,
            left: origin.x + bounds.top_left.x as f64 - slack,
            top: origin.y + bounds.top_left.y as f64 - slack,
            right: origin.x + bounds.bottom_right.x as f64 + slack,
            bottom: origin.y + bounds.bottom_right.y as f64 + slack,
        }
    }

    #[inline(always)]
    fn touches(&self, other: &Self) -> bool {
        (self.left <= other.right)
            & (other.left <= self.right)
            & (self.top <= other.bottom)
            & (other.top <= self.bottom)
    }
}

/// Two players whose boxes touch: an attack's `Clsn1` on a `Clsn2`, or two `Clsn1` for a
/// reversal.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Contact {
    pub attacker: usize,
    pub target: usize,
}

/// One of a player's projectiles: whose, and where in its list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ProjectileSlot {
    pub owner: usize,
    pub index: usize,
}

/// A projectile and a player whose boxes touch: its `Clsn1` on the player's `Clsn2`, or the
/// player's `Clsn1` on its `Clsn2`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ProjectileTouch {
    pub projectile: ProjectileSlot,
    pub player: usize,
}

/// A player that one of the projectiles of the root player at `owner`, its helpers' among them,
/// touched this tick with a projectile attack (`AP`): its other such projectiles pass it by
/// until the next tick. Follows Ikemen-GO.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct StruckByProjectile {
    pub owner: usize,
    pub player: usize,
}

/// Two projectiles of different players whose `Clsn2` touch, the first player's first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Clash {
    pub first: ProjectileSlot,
    pub second: ProjectileSlot,
}

/// What a tick found touching. It is worked out again from players on every tick, so a save
/// keeps none of it, and its room stays from tick to tick so that a tick allocates nothing.
/// Each list starts in the order of slots, and is put in the order what it holds is applied in
/// where that is another.
#[derive(Default)]
pub struct HitCheck {
    attackers: Vec<Placed>,
    targets: Vec<Placed>,
    projectile_attacks: Vec<Placed>,
    projectile_bodies: Vec<Placed>,
    /// What each placed projectile is, by the `entity` of its place.
    projectile_slots: Vec<ProjectileSlot>,
    pub(crate) hits: Vec<Contact>,
    /// The hits that land, once both ways are decided.
    pub(crate) landing: Vec<Contact>,
    pub(crate) reversals: Vec<Contact>,
    /// Players' attacks that reach projectiles, with `P`.
    pub(crate) strikes: Vec<ProjectileTouch>,
    pub(crate) projectile_hits: Vec<ProjectileTouch>,
    pub(crate) clashes: Vec<Clash>,
    /// Who projectile attacks touched this tick, which keeps their owners' other projectile
    /// attacks off them until the next.
    pub(crate) struck_by_projectiles: Vec<StruckByProjectile>,
    /// The players hit or made to guard this tick, by a player or a projectile, in the order it
    /// happened.
    pub(crate) hit_this_tick: Vec<usize>,
    /// The players an attack's `p1stateno` or `p2stateno` put in its state this tick.
    put_in_states: Vec<usize>,
}

impl HitCheck {
    /// Whether `slot` was hit, or made to guard, this tick.
    pub(crate) fn was_hit_this_tick(&self, slot: usize) -> bool {
        self.hit_this_tick.contains(&slot)
    }

    /// Notes that `slot` was hit, or made to guard, this tick, by an attack that put it in its
    /// `p2stateno` or, when not `put_in_state`, in a state of being hit. The first of the tick that
    /// doesn't ends what an attack of its own did before. Follows Ikemen-GO.
    pub(crate) fn mark_hit_this_tick(&mut self, slot: usize, put_in_state: bool) {
        if self.was_hit_this_tick(slot) {
            return;
        }
        self.hit_this_tick.push(slot);
        if !put_in_state {
            self.put_in_states.retain(|&put| put != slot);
        }
    }

    /// Whether an attack's `p1stateno` or `p2stateno` put `slot` in its state this tick.
    pub(crate) fn was_put_in_a_state(&self, slot: usize) -> bool {
        self.put_in_states.contains(&slot)
    }

    /// Notes that an attack's `p1stateno` or `p2stateno` put `slot` in its state this tick.
    pub(crate) fn mark_put_in_a_state(&mut self, slot: usize) {
        if !self.was_put_in_a_state(slot) {
            self.put_in_states.push(slot);
        }
    }

    /// Whether a projectile attack of the root player at `owner` touched `player` this tick.
    pub(crate) fn was_struck_by_projectile_of(&self, owner: usize, player: usize) -> bool {
        self.struck_by_projectiles
            .contains(&StruckByProjectile { owner, player })
    }

    /// Notes that a projectile attack of the root player at `owner` touched `player` this
    /// tick.
    pub(crate) fn mark_struck_by_projectile(&mut self, owner: usize, player: usize) {
        if !self.was_struck_by_projectile_of(owner, player) {
            self.struck_by_projectiles.push(StruckByProjectile { owner, player });
        }
    }

    /// Whether the last check found `attacker`'s attack boxes touching `target`'s hurt boxes,
    /// before any rule of who can hit whom.
    pub fn boxes_touched(&self, attacker: usize, target: usize) -> bool {
        self.hits
            .iter()
            .any(|contact| contact.attacker == attacker && contact.target == target)
    }

    /// Room for this many players, `roots` of them root players with room for
    /// `projectiles_per_root` projectiles each, their helpers' among them. Every pair a tick can
    /// find is reserved, so a tick never grows a list: each player's attack on each projectile,
    /// each projectile on each player, and each two projectiles of different roots.
    pub fn with_room(players: usize, roots: usize, projectiles_per_root: usize) -> Self {
        let projectiles = roots * projectiles_per_root;
        let root_pairs = roots * roots.saturating_sub(1) / 2;
        Self {
            attackers: Vec::with_capacity(players),
            targets: Vec::with_capacity(players),
            projectile_attacks: Vec::with_capacity(projectiles),
            projectile_bodies: Vec::with_capacity(projectiles),
            projectile_slots: Vec::with_capacity(projectiles),
            hits: Vec::with_capacity(players * players),
            landing: Vec::with_capacity(players * players),
            reversals: Vec::with_capacity(players * players),
            strikes: Vec::with_capacity(players * projectiles),
            projectile_hits: Vec::with_capacity(projectiles * players),
            clashes: Vec::with_capacity(root_pairs * projectiles_per_root * projectiles_per_root),
            struck_by_projectiles: Vec::with_capacity(roots * players),
            hit_this_tick: Vec::with_capacity(players),
            put_in_states: Vec::with_capacity(players),
        }
    }
}

/// A save holds nothing of a check: it is rebuilt from players. So copies are empty, with room.
impl Clone for HitCheck {
    fn clone(&self) -> Self {
        Self {
            attackers: Vec::with_capacity(self.attackers.capacity()),
            targets: Vec::with_capacity(self.targets.capacity()),
            projectile_attacks: Vec::with_capacity(self.projectile_attacks.capacity()),
            projectile_bodies: Vec::with_capacity(self.projectile_bodies.capacity()),
            projectile_slots: Vec::with_capacity(self.projectile_slots.capacity()),
            hits: Vec::with_capacity(self.hits.capacity()),
            landing: Vec::with_capacity(self.landing.capacity()),
            reversals: Vec::with_capacity(self.reversals.capacity()),
            strikes: Vec::with_capacity(self.strikes.capacity()),
            projectile_hits: Vec::with_capacity(self.projectile_hits.capacity()),
            clashes: Vec::with_capacity(self.clashes.capacity()),
            struck_by_projectiles: Vec::with_capacity(self.struck_by_projectiles.capacity()),
            hit_this_tick: Vec::with_capacity(self.hit_this_tick.capacity()),
            put_in_states: Vec::with_capacity(self.put_in_states.capacity()),
        }
    }

    fn clone_from(&mut self, _source: &Self) {}
}

/// Every check is the same as far as a fight's state goes.
impl PartialEq for HitCheck {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for HitCheck {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("HitCheck")
    }
}

/// The players the check reads, each as a [`CheckedPlayer`] when it asks, so that nothing is
/// made for slots it doesn't reach.
pub(crate) struct CheckedPlayers<'a> {
    /// Up to the last slot in use.
    pub players: &'a [Player],
    /// The fight's characters, whose boxes players' and projectiles' actions are of.
    pub characters: FightCharacters<'a>,
}

impl<'a> CheckedPlayers<'a> {
    /// The boxes of the actions of the character at `owner`.
    fn boxes(&self, owner: usize) -> &'a CollisionTable {
        &self.characters.get(owner).collision
    }

    fn len(&self) -> usize {
        self.players.len()
    }

    fn at(&self, slot: usize) -> CheckedPlayer<'a> {
        let player = &self.players[slot];
        let in_use = player.in_use;
        let attacks = in_use
            && player.attack.active
            && player
                .attack
                .definition
                .is_some_and(|definition| definition.reversal_attributes.is_none());
        CheckedPlayer {
            player,
            in_use,
            boxes: self.boxes(player.animation_owner),
            team: player.side as i32,
            affected_team: player
                .attack
                .definition
                .map_or(AffectedTeam::Enemy, |definition| definition.affected_team),
            attacks,
            reverses: in_use && player.attack.active && !attacks && player.attack.definition.is_some(),
        }
    }
}

/// What the check reads of a player: where its boxes are, and whether it attacks.
pub(crate) struct CheckedPlayer<'a> {
    pub player: &'a Player,
    /// Whether anyone is in its slot. A free slot has nothing to check.
    pub in_use: bool,
    pub boxes: &'a CollisionTable,
    pub team: i32,
    /// Whose players its attack reaches: `affectteam`.
    pub affected_team: AffectedTeam,
    /// Whether its attack can hit, or reverse, this tick.
    pub attacks: bool,
    pub reverses: bool,
}

/// What the check reads of a projectile: its boxes come from its animation owner's.
struct CheckedProjectile<'a> {
    projectile: &'a Projectile,
    boxes: &'a CollisionTable,
}

impl CheckedProjectile<'_> {
    fn element(&self) -> &ElementBoxes {
        self.boxes
            .element(self.projectile.boxes_from + self.projectile.animation.element() as u32)
    }

    fn facing_left(&self) -> bool {
        self.projectile.facing.is_left()
    }
}

impl CheckedPlayer<'_> {
    fn element(&self) -> &ElementBoxes {
        self.boxes
            .element(self.player.boxes_from + self.player.animation.element() as u32)
    }

    /// Where its boxes count from: where it is and where it is drawn from.
    fn origin(&self) -> GameVector {
        self.player.position + self.player.draw_offset
    }

    fn facing_left(&self) -> bool {
        self.player.facing.is_left()
    }
}

/// A box turned the way a player faces.
#[inline(always)]
fn facing(found: CollisionBox, facing_left: bool) -> CollisionBox {
    if facing_left {
        CollisionBox {
            top_left: IVec2::new(-found.bottom_right.x, found.top_left.y),
            bottom_right: IVec2::new(-found.top_left.x, found.bottom_right.y),
        }
    } else {
        found
    }
}

/// Whether any of `first`'s boxes touches any of `second`'s, `offset` being where `second` is
/// from `first`. Boxes that only meet at an edge touch, and the offset is taken whole, with
/// whatever fraction of a unit it has. Follows Ikemen-GO.
fn boxes_touch(
    first: &[CollisionBox],
    first_left: bool,
    second: &[CollisionBox],
    second_left: bool,
    offset: GameVector,
) -> bool {
    first.iter().any(|&one| {
        let one = facing(one, first_left);
        second.iter().any(|&other| {
            let other = facing(other, second_left);
            let other_left = other.top_left.x as f64 + offset.x;
            let other_right = other.bottom_right.x as f64 + offset.x;
            let other_top = other.top_left.y as f64 + offset.y;
            let other_bottom = other.bottom_right.y as f64 + offset.y;
            (one.top_left.x as f64 <= other_right)
                & (other_left <= one.bottom_right.x as f64)
                & (one.top_left.y as f64 <= other_bottom)
                & (other_top <= one.bottom_right.y as f64)
        })
    })
}

/// Whether an attack of the team `attacker`, which `affected` says whom it reaches, reaches a
/// player or a projectile of the team `target`: `affectteam`'s `E` reaches the other side's, `F`
/// its own side's, and `B` both.
#[inline(always)]
fn reaches(affected: AffectedTeam, attacker: i32, target: i32) -> bool {
    match affected {
        AffectedTeam::Enemy => attacker != target,
        AffectedTeam::Friend => attacker == target,
        AffectedTeam::Both => true,
    }
}

/// Where `to` is from `from`, whole: no part of a unit is cut. Follows Ikemen-GO.
fn offset_between(from: GameVector, to: GameVector) -> GameVector {
    to - from
}

impl HitCheck {
    /// Finds every attack touching a player it can be on, and every attack a reversal touches, by
    /// the slots of attackers then targets. What applies them puts them in its own order. A
    /// reversal's `affectteam` says whose attacks it reverses, as an attack's says whom it hits.
    /// Follows Ikemen-GO.
    pub(crate) fn find(&mut self, players: &CheckedPlayers) {
        self.attackers.clear();
        self.targets.clear();
        self.hits.clear();
        self.reversals.clear();
        self.hit_this_tick.clear();
        self.put_in_states.clear();
        for index in 0..players.len() {
            let checked = players.at(index);
            if !checked.in_use {
                continue;
            }
            let element = checked.element();
            let origin = checked.origin();
            if (checked.attacks || checked.reverses) && element.has_attack() {
                let bounds = facing(element.attack_bounds, checked.facing_left());
                self.attackers
                    .push(Placed::new(index, checked.team, origin, bounds, SLACK));
            }
            if element.has_hurt() {
                let bounds = facing(element.hurt_bounds, checked.facing_left());
                self.targets.push(Placed::new(index, checked.team, origin, bounds, 0.0));
            }
        }
        for attacker in &self.attackers {
            let attacking = &players.at(attacker.entity as usize);
            if attacking.attacks {
                for target in &self.targets {
                    let reached = target.entity != attacker.entity
                        && reaches(attacking.affected_team, attacker.team, target.team);
                    if reached && attacker.touches(target) {
                        let target_player = &players.at(target.entity as usize);
                        if Self::attack_touches(attacking, target_player, false) {
                            self.hits.push(Contact {
                                attacker: attacker.entity as usize,
                                target: target.entity as usize,
                            });
                        }
                    }
                }
            }
            if attacking.reverses {
                for other in &self.attackers {
                    let other_player = &players.at(other.entity as usize);
                    let reached =
                        other.entity != attacker.entity && reaches(attacking.affected_team, attacker.team, other.team);
                    if reached
                        && other_player.attacks
                        && attacker.touches(other)
                        && Self::attack_touches(attacking, other_player, true)
                    {
                        self.reversals.push(Contact {
                            attacker: attacker.entity as usize,
                            target: other.entity as usize,
                        });
                    }
                }
            }
        }
    }

    /// The exact test: `attacker`'s `Clsn1` against `target`'s `Clsn2`, or its `Clsn1` for a
    /// reversal.
    fn attack_touches(attacker: &CheckedPlayer, target: &CheckedPlayer, against_attack: bool) -> bool {
        let target_boxes = if against_attack {
            target.boxes.attack_boxes(target.element())
        } else {
            target.boxes.hurt_boxes(target.element())
        };
        boxes_touch(
            attacker.boxes.attack_boxes(attacker.element()),
            attacker.facing_left(),
            target_boxes,
            target.facing_left(),
            offset_between(attacker.origin(), target.origin()),
        )
    }
}

impl HitCheck {
    /// Finds what touches between projectiles and players, after [`find`](Self::find): players'
    /// attacks with `P` on projectiles, projectiles on players, then projectiles of different
    /// players on each other.
    pub(crate) fn find_projectiles(&mut self, players: &CheckedPlayers) {
        self.projectile_attacks.clear();
        self.projectile_bodies.clear();
        self.projectile_slots.clear();
        self.strikes.clear();
        self.projectile_hits.clear();
        self.clashes.clear();
        self.struck_by_projectiles.clear();
        for owner in 0..players.len() {
            let checked = players.at(owner);
            if !checked.in_use {
                continue;
            }
            for (index, projectile) in checked.player.projectiles.iter().enumerate() {
                let checked_projectile = CheckedProjectile {
                    projectile,
                    boxes: players.boxes(projectile.animation_owner),
                };
                let element = checked_projectile.element();
                let entity = self.projectile_slots.len();
                self.projectile_slots.push(ProjectileSlot { owner, index });
                let origin = projectile.position;
                let left = checked_projectile.facing_left();
                if projectile.can_hit() && element.has_attack() {
                    let bounds = facing(element.attack_bounds, left);
                    self.projectile_attacks
                        .push(Placed::new(entity, checked.team, origin, bounds, SLACK));
                }
                if projectile.is_live() && element.has_hurt() {
                    let bounds = facing(element.hurt_bounds, left);
                    self.projectile_bodies
                        .push(Placed::new(entity, checked.team, origin, bounds, SLACK));
                }
            }
        }
        for player in &self.attackers {
            let attacking = &players.at(player.entity as usize);
            let strikes = attacking.attacks
                && attacking
                    .player
                    .attack
                    .definition
                    .is_some_and(|definition| definition.hit_flags.projectiles);
            if !strikes {
                continue;
            }
            for body in &self.projectile_bodies {
                let slot = self.projectile_slots[body.entity as usize];
                let reached =
                    slot.owner != player.entity as usize && reaches(attacking.affected_team, player.team, body.team);
                if !reached || !player.touches(body) {
                    continue;
                }
                let projectile = Self::checked_projectile(players, slot);
                let touches = boxes_touch(
                    attacking.boxes.attack_boxes(attacking.element()),
                    attacking.facing_left(),
                    projectile.boxes.hurt_boxes(projectile.element()),
                    projectile.facing_left(),
                    offset_between(attacking.origin(), projectile.projectile.position),
                );
                if touches {
                    self.strikes.push(ProjectileTouch {
                        projectile: slot,
                        player: player.entity as usize,
                    });
                }
            }
        }
        for attack in &self.projectile_attacks {
            let slot = self.projectile_slots[attack.entity as usize];
            let projectile = Self::checked_projectile(players, slot);
            let affected = projectile.projectile.definition.affected_team;
            for target in &self.targets {
                let reached = target.entity as usize != slot.owner && reaches(affected, attack.team, target.team);
                if !reached || !attack.touches(target) {
                    continue;
                }
                let hit = &players.at(target.entity as usize);
                let touches = boxes_touch(
                    projectile.boxes.attack_boxes(projectile.element()),
                    projectile.facing_left(),
                    hit.boxes.hurt_boxes(hit.element()),
                    hit.facing_left(),
                    offset_between(projectile.projectile.position, hit.origin()),
                );
                if touches {
                    self.projectile_hits.push(ProjectileTouch {
                        projectile: slot,
                        player: target.entity as usize,
                    });
                }
            }
        }
        for (place, first) in self.projectile_bodies.iter().enumerate() {
            let first_slot = self.projectile_slots[first.entity as usize];
            for second in &self.projectile_bodies[place + 1..] {
                let second_slot = self.projectile_slots[second.entity as usize];
                if second_slot.owner == first_slot.owner || !first.touches(second) {
                    continue;
                }
                let one = Self::checked_projectile(players, first_slot);
                let other = Self::checked_projectile(players, second_slot);
                // They meet when either reaches the other's team.
                let meet = reaches(one.projectile.definition.affected_team, first.team, second.team)
                    || reaches(other.projectile.definition.affected_team, second.team, first.team);
                if !meet {
                    continue;
                }
                let touches = boxes_touch(
                    one.boxes.hurt_boxes(one.element()),
                    one.facing_left(),
                    other.boxes.hurt_boxes(other.element()),
                    other.facing_left(),
                    offset_between(one.projectile.position, other.projectile.position),
                );
                if touches {
                    self.clashes.push(Clash {
                        first: first_slot,
                        second: second_slot,
                    });
                }
            }
        }
    }

    fn checked_projectile<'a>(players: &CheckedPlayers<'a>, slot: ProjectileSlot) -> CheckedProjectile<'a> {
        let projectile = &players.players[slot.owner].projectiles[slot.index];
        CheckedProjectile {
            projectile,
            boxes: players.boxes(projectile.animation_owner),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(left: i32, top: i32, right: i32, bottom: i32) -> CollisionBox {
        CollisionBox::between(IVec2::new(left, top), IVec2::new(right, bottom))
    }

    #[test]
    fn boxes_that_meet_at_an_edge_touch() {
        let fist = [boxed(10, -80, 30, -70)];
        let body = [boxed(-15, -90, 15, 0)];
        // The body's left edge is at 30, where the fist ends.
        assert!(boxes_touch(&fist, false, &body, false, GameVector::new(45.0, 0.0)));
        assert!(!boxes_touch(&fist, false, &body, false, GameVector::new(45.5, 0.0)));
        // Its top at -80 meets the fist's top.
        let low_body = [boxed(-15, -70, 15, 0)];
        assert!(boxes_touch(&fist, false, &low_body, false, GameVector::new(20.0, 0.0)));
        assert!(!boxes_touch(
            &fist,
            false,
            &low_body,
            false,
            GameVector::new(20.0, 0.25)
        ));
    }

    #[test]
    fn facing_left_mirrors_a_box() {
        let fist = [boxed(10, -80, 30, -70)];
        let body = [boxed(-15, -90, 15, 0)];
        // Facing left, the fist reaches from -30 to -10, so a body 45 to the left touches it.
        assert!(boxes_touch(&fist, true, &body, true, GameVector::new(-45.0, 0.0)));
        assert!(!boxes_touch(&fist, true, &body, false, GameVector::new(45.0, 0.0)));
    }

    #[test]
    fn the_offset_keeps_its_fraction() {
        let offset = offset_between(GameVector::new(10.25, -3.5), GameVector::new(-20.0, 4.0));
        assert_eq!(offset, GameVector::new(-30.25, 7.5));
        // A fist ending at 30 doesn't reach a body starting a quarter unit beyond it.
        let fist = [boxed(10, -80, 30, -70)];
        let body = [boxed(0, -90, 20, 0)];
        let from = GameVector::new(0.0, 0.0);
        assert!(!boxes_touch(
            &fist,
            false,
            &body,
            false,
            offset_between(from, GameVector::new(30.25, 0.0))
        ));
        assert!(boxes_touch(
            &fist,
            false,
            &body,
            false,
            offset_between(from, GameVector::new(29.75, 0.0))
        ));
    }

    #[test]
    fn a_projectile_attack_keeps_its_owners_others_off_a_player_until_the_next_tick() {
        let mut check = HitCheck::with_room(4, 2, 2);
        assert!(!check.was_struck_by_projectile_of(0, 1));
        check.mark_struck_by_projectile(0, 1);
        check.mark_struck_by_projectile(0, 1);
        assert!(check.was_struck_by_projectile_of(0, 1));
        assert!(!check.was_struck_by_projectile_of(1, 1), "another owner's still can");
        assert!(
            !check.was_struck_by_projectile_of(0, 2),
            "and others can still be struck"
        );
        assert_eq!(check.struck_by_projectiles.len(), 1);
    }
}
