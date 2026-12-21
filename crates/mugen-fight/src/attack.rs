//! [`Attack`]: what a player keeps about the hits it gives.

use crate::HitDefinition;

/// One player it has hit or been guarded by, while that lasts.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Target {
    /// Its `ID`, which outlives where it is among players.
    pub id: i32,
    /// What juggles it can still take from this attacker.
    pub juggle_points: i32,
}

/// What a player keeps about the hits it gives: its attack, whom it reached, and what came of it.
#[derive(Clone, PartialEq, Debug)]
pub struct Attack {
    /// What the last `HitDef` or `ReversalDef` said. `None` before the first.
    pub definition: Option<HitDefinition>,
    /// Whether it can still hit: until a change of state, a `hitonce` hit or a reversal.
    pub active: bool,
    /// The `ID`s of those its attack has reached since its `HitDef` or `ReversalDef` last fired,
    /// hit, guarded or taken by a `HitOverride`, in the order it reached them: it reaches each
    /// only once, and firing the controller again starts a new attack, which has reached no
    /// one. Follows Ikemen-GO, and the documentation's walk-through of `HitDef`, which hits at
    /// most once for each time it is triggered. Kept by the attacker, by `ID`, which outlives
    /// where a player is among players. Its room is kept ready as `targets`' is.
    pub reached: Vec<i32>,
    /// How many attacks it has started, a `HitDef` or `ReversalDef` firing each: what tells one
    /// of its attacks from the next. No rule of the fight reads it.
    pub started: u32,
    /// Whom it reaches, in the order it first reached them: a new target goes after the others
    /// and one hit again keeps its place. There is no limit on how many. Follows Ikemen-GO.
    pub targets: Vec<Target>,
    /// The `juggle` of the state it is in, which its next falling hit costs.
    pub juggle: i32,
    /// What its hits' damage is multiplied by: `attack` and `AttackMulSet`.
    pub attack_multiplier: f32,
    /// How close an opponent has to be to start guarding: `attack.dist`, `guard.dist` or
    /// `AttackDist`, in game units.
    pub guard_distance: f64,
    /// Push away from a corner it hit someone into, slowing each tick.
    pub corner_push: f64,
}

/// Room for targets that no fight goes past: everyone it can hold. A player has no limit on
/// targets of its own; this is only the room kept ready so that holding them allocates nothing.
pub(crate) const TARGETS_KEPT: usize = crate::player_slots::MOST_PLAYER_SLOTS;

impl Target {
    /// A target first reached, with nothing of the attack yet.
    pub(crate) fn reached(id: i32, juggle_points: i32) -> Self {
        Self { id, juggle_points }
    }
}

impl Default for Attack {
    fn default() -> Self {
        Self::with_lists(Vec::with_capacity(TARGETS_KEPT), Vec::with_capacity(TARGETS_KEPT))
    }
}

impl Attack {
    /// No attack, which has reached no one, with `targets` and `reached` emptied for its lists,
    /// so starting again allocates nothing.
    pub(crate) fn with_lists(mut targets: Vec<Target>, mut reached: Vec<i32>) -> Self {
        targets.clear();
        reached.clear();
        Self {
            definition: None,
            active: false,
            reached,
            started: 0,
            targets,
            juggle: 0,
            attack_multiplier: 1.0,
            guard_distance: 0.0,
            corner_push: 0.0,
        }
    }

    /// Copies another's over this one, keeping the room it has.
    pub(crate) fn copy_from(&mut self, source: &Self) {
        let Self {
            definition,
            active,
            reached,
            started,
            targets,
            juggle,
            attack_multiplier,
            guard_distance,
            corner_push,
        } = source;
        self.definition = *definition;
        self.active = *active;
        self.reached.clone_from(reached);
        self.started = *started;
        self.targets.clone_from(targets);
        self.juggle = *juggle;
        self.attack_multiplier = *attack_multiplier;
        self.guard_distance = *guard_distance;
        self.corner_push = *corner_push;
    }

    /// A `HitDef` or `ReversalDef` that fires: a new attack, which has reached no one yet.
    pub(crate) fn start(&mut self) {
        self.reached.clear();
        self.started = self.started.wrapping_add(1);
    }

    /// Whether this attack has reached the player with `id`, hit, guarded or taken by its
    /// `HitOverride`.
    pub fn has_reached(&self, id: i32) -> bool {
        self.reached.contains(&id)
    }

    /// This attack has reached the player with `id`, if it hadn't already.
    pub(crate) fn reach(&mut self, id: i32) {
        if !self.has_reached(id) {
            self.reached.push(id);
        }
    }

    pub fn target(&self, id: i32) -> Option<&Target> {
        self.targets.iter().find(|target| target.id == id)
    }

    pub(crate) fn target_mut(&mut self, id: i32) -> Option<&mut Target> {
        self.targets.iter_mut().find(|target| target.id == id)
    }

    /// The target with `id`, reached now if it wasn't already. A new one goes after the others,
    /// with `juggle_points` to take; one held already keeps its place and what it has left.
    pub(crate) fn add_target(&mut self, id: i32, juggle_points: i32) -> &mut Target {
        let place = match self.targets.iter().position(|target| target.id == id) {
            Some(place) => place,
            None => {
                self.targets.push(Target::reached(id, juggle_points));
                self.targets.len() - 1
            }
        };
        &mut self.targets[place]
    }
}

crate::digest_fields!(Target { id, juggle_points });
crate::digest_fields!(Attack {
    definition,
    active,
    reached,
    started,
    targets,
    juggle,
    attack_multiplier,
    guard_distance,
    corner_push,
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_have_no_limit_and_keep_the_order_they_were_reached_in() {
        let mut attack = Attack::default();
        let reached = TARGETS_KEPT as i32 + 3;
        for id in 0..reached {
            attack.add_target(id, 15);
        }
        assert_eq!(attack.targets.len(), reached as usize);
        let ids: Vec<i32> = attack.targets.iter().map(|target| target.id).collect();
        assert_eq!(ids, (0..reached).collect::<Vec<_>>());
    }

    #[test]
    fn an_attack_reaches_each_once_and_a_new_one_has_reached_no_one() {
        let mut attack = Attack::default();
        attack.start();
        attack.reach(56);
        attack.reach(57);
        attack.reach(56);
        assert_eq!(attack.reached, [56, 57], "each once, in the order reached");
        assert!(attack.has_reached(57) && !attack.has_reached(58));
        let first = attack.started;
        attack.start();
        assert!(!attack.has_reached(56), "a new attack has reached no one");
        assert_ne!(attack.started, first, "and is told from the last");
    }

    #[test]
    fn a_copy_keeps_whom_its_attack_reached_and_the_digest_follows_it() {
        let digest_of = |attack: &Attack| {
            let mut hasher = crate::state_digest::StateHasher::new();
            crate::state_digest::StateDigest::digest_into(attack, &mut hasher);
            hasher.finish()
        };
        let mut attack = Attack::default();
        attack.start();
        let before = digest_of(&attack);
        attack.reach(56);
        assert_ne!(digest_of(&attack), before, "whom it reached");
        let mut copy = Attack::default();
        copy.copy_from(&attack);
        assert_eq!(copy, attack);
        assert_eq!(digest_of(&copy), digest_of(&attack));
        let reached = digest_of(&attack);
        attack.start();
        assert_ne!(digest_of(&attack), reached, "a new attack");
    }

    #[test]
    fn a_target_hit_again_keeps_its_place_and_what_it_has_left() {
        let mut attack = Attack::default();
        attack.add_target(56, 15).juggle_points = 4;
        attack.add_target(57, 15);
        let again = attack.add_target(56, 15);
        assert_eq!(again.juggle_points, 4);
        assert_eq!(attack.targets.len(), 2);
        assert_eq!(attack.targets[0].id, 56);
        assert_eq!(attack.targets[1].id, 57);
    }
}
