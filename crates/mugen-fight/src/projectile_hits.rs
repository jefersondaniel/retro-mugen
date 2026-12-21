//! What the projectile contacts a tick found do: players' attacks with `P` on projectiles,
//! projectiles on players, and projectiles on each other.

use std::cmp::Ordering;

use mugen_expressions::cell;
use mugen_states::Assertion;

use crate::fight_tick::FightWorld;
use crate::hit_check::{Clash, ProjectileSlot, ProjectileTouch};
use crate::hit_resolution::{Landed, Landing, ProjectileOrigin};
use crate::projectile::{ProjectileContact, ProjectileContactKind, ProjectilePhase};
use crate::Projectile;

/// The kinds of a projectile attack, `NP`, `SP` and `HP`: three levels of the third kind, as
/// attributes hold them.
const PROJECTILE_ATTACK_KINDS: u16 = 0b100_100_100;

impl FightWorld<'_> {
    fn projectile(&self, slot: ProjectileSlot) -> &Projectile {
        &self.players[slot.owner].projectiles[slot.index]
    }

    fn projectile_mut(&mut self, slot: ProjectileSlot) -> &mut Projectile {
        &mut self.players[slot.owner].projectiles[slot.index]
    }

    /// Applies what touched projectiles this tick: projectiles meeting first, then players'
    /// attacks with `P` on projectiles, then projectiles on players in the order the check found
    /// them, then what landing did to each projectile; then each root's projectiles are counted.
    /// Follows Ikemen-GO.
    pub(crate) fn resolve_projectile_contacts(&mut self) {
        let players = &*self.players;
        self.hit_check
            .clashes
            .sort_unstable_by(|first, second| clash_order(players, *first, *second));
        for index in 0..self.hit_check.clashes.len() {
            let clash = self.hit_check.clashes[index];
            self.clash(clash);
        }
        self.resolve_strikes();
        for index in 0..self.hit_check.projectile_hits.len() {
            let touch = self.hit_check.projectile_hits[index];
            self.try_projectile_hit(touch);
        }
        self.settle_projectiles_that_landed();
        for slot in 0..self.players.reach() {
            if self.players[slot].in_use && self.players[slot].helper.is_none() {
                self.count_projectiles(slot);
            }
        }
    }

    /// Players' attacks with `P` that reach projectiles: the projectile is cancelled outright,
    /// its owner told so, and the attacker goes to its `p1stateno`, out of control. The attack
    /// can still hit, takes no hit from the projectile and plays no sound. Follows Ikemen-GO.
    fn resolve_strikes(&mut self) {
        for index in 0..self.hit_check.strikes.len() {
            let ProjectileTouch {
                projectile: slot,
                player,
            } = self.hit_check.strikes[index];
            let projectile = self.projectile(slot);
            if !projectile.is_live() || projectile.hits <= 0 {
                continue;
            }
            let Some(definition) = self.players[player].attack_that_can_hit().copied() else {
                continue;
            };
            if let Some(state) = definition.attacker_state {
                let striking = &mut self.players[player];
                striking.state_owner = definition.state_owner;
                striking.cells[cell::CONTROL] = 0;
                self.change_state(player, state);
            }
            self.cancel_projectile(slot);
        }
    }

    /// A projectile ends cancelled, which its owner's `ProjCancelTime` tells.
    fn cancel_projectile(&mut self, slot: ProjectileSlot) {
        let projectile = self.projectile_mut(slot);
        projectile.end(ProjectilePhase::Cancelled);
        let id = projectile.id;
        self.record_projectile_contact(slot.owner, ProjectileContactKind::Cancelled, id);
    }

    /// Whether `target` can be hit by the projectile at all, before its guard: the owner isn't
    /// lying down, which keeps all its projectiles from hitting while it lasts, and `target` is not
    /// kept out by another projectile attack of the same owner this tick, nor by the juggles it has
    /// left against the owner. A target with no life left is hit as any other, whatever its
    /// state: only its hit flags and `NotHitBy` keep it out. Follows Ikemen-GO.
    fn projectile_can_hit(&self, slot: ProjectileSlot, target: usize) -> bool {
        let projectile = self.projectile(slot);
        let owner = slot.owner;
        let hit = &self.players[target];
        let owner_lies = self.players[owner].state_type() == mugen_expressions::StateType::LyingDown;
        if owner_lies || !projectile.can_hit() || hit.get_hit.unhittable_time > 0 {
            return false;
        }
        let definition = &projectile.definition;
        if is_projectile_attack(projectile) && self.hit_check.was_struck_by_projectile_of(owner, target) {
            return false;
        }
        let juggles = self.players[owner].assertions.contains(Assertion::NoJuggleCheck)
            || projectile.air_juggle <= self.juggle_points_left(owner, target);
        juggles
            && definition.hit_flags.reach(self.hit_target(target))
            && hit
                .hit_by
                .iter()
                .all(|slot| definition.attributes.shares_with(slot.attributes))
    }

    /// The juggles `target` can still take from `owner`: what its target entry has left, or
    /// all of `airjuggle` before the first.
    fn juggle_points_left(&self, owner: usize, target: usize) -> i32 {
        let id = self.players[target].cells[cell::ID];
        self.players[owner]
            .attack
            .target(id)
            .map_or(self.character_of(owner).constants.air_juggle, |entry| {
                entry.juggle_points
            })
    }

    /// One projectile on one player: a guard, a hit, or nothing, with the same rules as a player's
    /// attack. The player becomes the owner's target only when it lands.
    /// A hit taken by an override gives the owner power but no combo hits, and one of no type
    /// neither. A projectile attack that got this far keeps the owner's other projectile attacks
    /// off the player until the next tick, whatever it did. The projectile's pause is its
    /// `pausetime`, or `guard.pausetime` on a guard, a tick less for an owner made for rules older
    /// than 1.0. What it does to the projectile waits until every projectile has been tried.
    /// Follows Ikemen-GO.
    fn try_projectile_hit(&mut self, touch: ProjectileTouch) {
        let ProjectileTouch {
            projectile: slot,
            player: target,
        } = touch;
        let owner = slot.owner;
        if !self.projectile_can_hit(slot, target) {
            return;
        }
        let projectile = self.projectile(slot);
        let projectile_attack = is_projectile_attack(projectile);
        let definition = projectile.definition;
        let landing = Landing {
            attacker: owner,
            target,
            definition,
            projectile: Some(ProjectileOrigin {
                position: projectile.position,
                facing: projectile.facing,
                air_juggle: projectile.air_juggle,
            }),
        };
        let landed = self.apply_landing(&landing, definition.attack_multiplier);
        let contact = match landed {
            Landed::Missed => None,
            Landed::Hit => Some((ProjectileContactKind::Hit, definition.pause_time[0])),
            Landed::Guarded => Some((ProjectileContactKind::Guarded, definition.guard_pause_time[0])),
        };
        if let Some((kind, written)) = contact {
            let pause = self.pause_of(owner, written);
            let projectile = self.projectile_mut(slot);
            projectile.landed = true;
            projectile.touched = true;
            projectile.hit_pause = pause;
            let id = projectile.id;
            self.record_projectile_contact(owner, kind, id);
        }
        if projectile_attack {
            self.hit_check.mark_struck_by_projectile(owner, target);
        }
    }

    /// Adds `target` to whom `owner` reached, after the others, with the owner's `airjuggle`
    /// points to take, without marking any attack of the owner's. Follows Ikemen-GO.
    pub(crate) fn add_target_once(&mut self, owner: usize, target: usize) {
        let air_juggle = self.character_of(owner).constants.air_juggle;
        let id = self.players[target].cells[cell::ID];
        self.players[owner].attack.add_target(id, air_juggle);
    }

    /// A projectile's `air.juggle`, paid by a hit on `owner`'s target that finds or leaves it
    /// falling, unless the owner has `NoJuggleCheck`. Follows Ikemen-GO.
    pub(crate) fn pay_projectile_juggle(&mut self, owner: usize, target: usize, air_juggle: i32) {
        if self.players[owner].assertions.contains(Assertion::NoJuggleCheck) {
            return;
        }
        let id = self.players[target].cells[cell::ID];
        if let Some(entry) = self.players[owner].attack.target_mut(id) {
            entry.juggle_points -= air_juggle;
        }
    }

    fn record_projectile_contact(&mut self, owner: usize, kind: ProjectileContactKind, id: i32) {
        self.players[owner].projectile_contact = ProjectileContact {
            kind: Some(kind),
            id,
            time: 0,
        };
    }

    /// What landing did to each projectile that landed this tick, once: a hit less, then it
    /// stands still and can't hit for a while, or it ends with its last hit, which leaves it no
    /// pause ([`Projectile::end`]). Its `air.juggle` is paid once: its later hits cost nothing.
    /// Follows Ikemen-GO but for that pause.
    fn settle_projectiles_that_landed(&mut self) {
        for player in self.players.reached_mut().iter_mut() {
            for projectile in player.projectiles.iter_mut().filter(|projectile| projectile.landed) {
                projectile.landed = false;
                projectile.air_juggle = 0;
                projectile.hits -= 1;
                if projectile.hits <= 0 && projectile.removed_by_last_hit {
                    projectile.end(ProjectilePhase::Hit);
                } else {
                    projectile.miss_time_left = projectile.miss_time;
                }
            }
        }
    }

    /// Two projectiles that meet, each in turn against the other: one of higher priority than
    /// the other loses a point of priority, else it loses a hit. Out of hits, it is cancelled;
    /// with hits left, it stands still for its `pausetime`. Equal priorities cancel each other
    /// a hit. Two that no longer fly don't meet. True when they clashed. Follows Ikemen-GO.
    fn clash(&mut self, clash: Clash) -> bool {
        if !self.projectile(clash.first).is_live() || !self.projectile(clash.second).is_live() {
            return false;
        }
        self.lose_to(clash.first, clash.second);
        self.lose_to(clash.second, clash.first);
        true
    }

    /// What `slot` loses meeting `other`.
    fn lose_to(&mut self, slot: ProjectileSlot, other: ProjectileSlot) {
        let other_priority = self.projectile(other).priority;
        let projectile = self.projectile_mut(slot);
        let outcome = clash_outcome(
            ClashSide {
                priority: projectile.priority,
                hits: projectile.hits,
            },
            other_priority,
        );
        projectile.priority = outcome.priority;
        projectile.hits = outcome.hits;
        if outcome.hits > 0 {
            projectile.hit_pause = projectile.definition.pause_time[0].max(0);
        } else {
            projectile.hit_pause = 0;
            self.cancel_projectile(slot);
        }
    }
}

/// Whether a projectile's attack is of a projectile kind, `NP`, `SP` or `HP`.
fn is_projectile_attack(projectile: &Projectile) -> bool {
    projectile.definition.attributes.kinds & PROJECTILE_ATTACK_KINDS != 0
}

/// A projectile's part in a clash: its priority and its hits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct ClashSide {
    priority: i32,
    hits: i32,
}

/// What one projectile of `side` keeps meeting one of `other_priority`: a point of priority
/// less when its priority is higher, else a hit less. Follows Ikemen-GO.
fn clash_outcome(side: ClashSide, other_priority: i32) -> ClashSide {
    if side.priority > other_priority {
        ClashSide {
            priority: side.priority - 1,
            ..side
        }
    } else {
        ClashSide {
            hits: side.hits - 1,
            ..side
        }
    }
}

/// The order projectiles meet in: each first projectile in the order the check found it, and
/// for one, the others nearest first, up and down counting as much as along. Follows Ikemen-GO.
fn clash_order(players: &crate::player_slots::PlayerSlots, first: Clash, second: Clash) -> Ordering {
    let at = |slot: ProjectileSlot| &players[slot.owner].projectiles[slot.index];
    let distance = |clash: Clash| {
        let apart = at(clash.second).position - at(clash.first).position;
        apart.x * apart.x + apart.y * apart.y
    };
    let by_place =
        |one: ProjectileSlot, other: ProjectileSlot| one.owner.cmp(&other.owner).then(one.index.cmp(&other.index));
    by_place(first.first, second.first)
        .then_with(|| distance(first).total_cmp(&distance(second)))
        .then_with(|| by_place(first.second, second.second))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two meeting projectiles, each against the other in turn.
    fn meet(first: ClashSide, second: ClashSide) -> [ClashSide; 2] {
        let first = clash_outcome(first, second.priority);
        let second = clash_outcome(second, first.priority);
        [first, second]
    }

    #[test]
    fn a_projectile_of_higher_priority_loses_a_point_and_the_other_a_hit() {
        let [winner, loser] = meet(ClashSide { priority: 3, hits: 2 }, ClashSide { priority: 1, hits: 1 });
        assert_eq!(winner, ClashSide { priority: 2, hits: 2 });
        assert_eq!(loser, ClashSide { priority: 1, hits: 0 }, "out of hits, cancelled");
    }

    #[test]
    fn equal_priorities_each_lose_a_hit() {
        let [first, second] = meet(ClashSide { priority: 2, hits: 1 }, ClashSide { priority: 2, hits: 1 });
        assert_eq!(first, ClashSide { priority: 2, hits: 0 });
        assert_eq!(second, ClashSide { priority: 2, hits: 0 });
    }

    #[test]
    fn the_second_meets_the_priority_the_first_is_left_with() {
        // 2 against 1: the first drops to 1, so the second, at 1, loses a hit and not a point.
        let [first, second] = meet(ClashSide { priority: 2, hits: 1 }, ClashSide { priority: 1, hits: 2 });
        assert_eq!(first, ClashSide { priority: 1, hits: 1 });
        assert_eq!(second, ClashSide { priority: 1, hits: 1 });
    }

    #[test]
    fn projectile_attacks_are_the_third_kind_of_each_level() {
        let kinds = mugen_expressions::HitAttributes::kinds_named("ap").expect("AP");
        assert_eq!(kinds, PROJECTILE_ATTACK_KINDS);
    }
}
