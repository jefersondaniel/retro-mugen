//! What the hits a tick found do: which land, in what order, and what each does to both sides.
//!
//! When two players' attacks reach each other on one tick, `priority` says which can land. That is
//! decided for every pair before any attack is applied. Then the attacks are tried one after
//! another, the player with the lower `ID` first, and each finds what the ones before it did: a
//! throw leaves its thrower out of reach, and an attack with `p1stateno` is lost once its player
//! is hit.

use std::cmp::Ordering;

use mugen_expressions::{cell, HitAttributes, MoveType, StateType};
use mugen_geometry::GameVector;
use mugen_states::{Assertion, HitAnimationType, HitTarget, HitType, PriorityClass};

use crate::fight_sound::VOICE_CHANNEL;
use crate::fight_tick::FightWorld;
use crate::get_hit::KEEP_FALL_VELOCITY;
use crate::hit_check::Contact;
use crate::hit_definition::{HitDefinition, HitSound, HitVelocity, Spark, NO_ID, NO_SPARK, REFERENCE_GAME_WIDTH};
use crate::hold::HoldTime;
use crate::player::HitOverrideSlot;
use crate::player_slots::{PlayerSlots, SlotFlags};
use crate::state_controllers::FULL_VOLUME_SCALE;
use crate::{
    Explod, ExplodAnimations, Facing, FightSoundChannel, GetHit, Player, PlayerInSlot, StoppedSounds, WinIcon,
    MOST_PLAYER_SLOTS,
};

/// Where a guarded hit sends a player standing, crouching and in the air.
const GUARD_SHAKE_STATES: [i32; 3] = [150, 152, 154];
/// Where a hit sends a player standing, crouching, in the air, tripped and lying down.
const STANDING_HIT_STATE: i32 = 5000;
const CROUCHING_HIT_STATE: i32 = 5010;
const AIR_HIT_STATE: i32 = 5020;
const TRIP_HIT_STATE: i32 = 5070;
const LYING_HIT_STATE: i32 = 5080;
/// Where a player its attacker lets go of falls from.
const RELEASED_STATE: i32 = 5050;
/// What a hit that knocks out adds to its target's velocity, in units of a game of the reference
/// width: a push away from the attacker, an upward speed, the least lift on the ground and in the
/// air, and what a ground hit that doesn't lift keeps of its horizontal speed. Follows Ikemen-GO's
/// defaults.
const KNOCK_OUT_PUSH_X: f64 = 2.5;
const KNOCK_OUT_LIFT_Y: f64 = -2.0;
const KNOCK_OUT_GROUND_LIFT: f64 = -6.0;
const KNOCK_OUT_AIR_LIFT: f64 = -3.0;
const KNOCK_OUT_GROUND_SLOWING: f64 = 0.66;
/// The lift a falling hit gives one that it wouldn't lift, so it goes up into the air.
const FALLING_LIFT: f64 = -0.001;
/// The least damage a hit that takes any takes.
const LEAST_DAMAGE: f64 = 1.0;
/// The life a hit with `kill` off leaves its target, with the tick's earlier hits counted.
const LIFE_KILL_OFF_LEAVES: i32 = 1;
/// The least pause a landing gives, a hit's, a guard's, a reversal's or a projectile's alike:
/// none.
const NO_PAUSE: i32 = 0;
/// How much `UniqHitCount` grows for each target a hit lands on, whatever its `numhits`: two
/// targets hit by one attack add 2, as the docs say. Follows Ikemen-GO.
const UNIQUE_HITS_PER_TARGET: i32 = 1;
/// How many ticks shorter the pauses are that the attacks of a character older than 1.0 give
/// whose attack it is, or the projectile that landed. Follows Ikemen-GO.
const OLDER_RULES_SHORTER_PAUSE: i32 = 1;

/// Where a projectile that lands is, which counts in place of its player for where its target
/// is pushed and its spark shows.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct ProjectileOrigin {
    pub position: GameVector,
    pub facing: Facing,
    /// Its `air.juggle`, which a hit on a falling target costs.
    pub air_juggle: i32,
}

/// What came of an attack that landed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Landed {
    /// A rule kept it off its target: it did nothing.
    Missed,
    Guarded,
    /// A hit: one a `HitOverride` took and one of no type for how the target stands among them.
    Hit,
}

/// What a guard or hit that lands needs of its attack, read once. `attacker` is the player whose
/// attack it is, and for a projectile, the player that fired it.
pub(crate) struct Landing {
    pub attacker: usize,
    pub target: usize,
    pub definition: HitDefinition,
    /// `None` for a player's own attack.
    pub projectile: Option<ProjectileOrigin>,
}

/// Ticks a throw keeps a player from being hit: its attacker's pause and one more. Follows
/// Ikemen-GO.
fn throw_protection(definition: &HitDefinition) -> i32 {
    definition.pause_time[0] + 1
}

impl FightWorld<'_> {
    /// Whether `attacker`'s attack can hit `target` this tick, before priority: whether it can
    /// hit at all ([`Player::attack_that_can_hit`](crate::Player::attack_that_can_hit)), the
    /// target can be hit by it, it hasn't hit it already, and their states allow it. It doesn't
    /// look at boxes, which the check did.
    ///
    /// A target with no life left is hit as any other, standing or still being hit: what keeps
    /// a knocked-out player from being hit is its states (the common states' hit flags,
    /// `NotHitBy`) and the round's flow. Follows Ikemen-GO, which has no life check there.
    fn can_hit(&self, attacker: usize, target: usize) -> bool {
        let attacking = &self.players[attacker];
        let attack = &attacking.attack;
        let Some(definition) = attacking.attack_that_can_hit() else {
            return false;
        };
        let hit = &self.players[target];
        if hit.get_hit.unhittable_time > 0 {
            return false;
        }
        let attacker_id = attacking.cells[cell::ID];
        let last = &hit.get_hit;
        // Follows Ikemen-GO: `chainid` goes by the last hit's `id` whoever gave it, as a partner's
        // or a helper's, where the documentation speaks of the attacker's own. `nochainid` does go
        // by the attacker.
        if definition.chain_id != NO_ID && last.hit_id != definition.chain_id {
            return false;
        }
        if last.attacker_id == attacker_id && definition.no_chain_id.contains(&last.hit_id) && last.hit_id != NO_ID {
            return false;
        }
        let target_id = hit.cells[cell::ID];
        // An attack reaches each target once, from the tick its controller fired. Follows
        // Ikemen-GO, and the documentation's walk-through of `HitDef`.
        if attack.has_reached(target_id) {
            return false;
        }
        let entry = attack.target(target_id);
        if !attacking.assertions.contains(Assertion::NoJuggleCheck)
            && entry.is_some_and(|entry| entry.juggle_points < attack.juggle)
        {
            return false;
        }
        if !definition.hit_flags.reach(self.hit_target(target)) {
            return false;
        }
        // What it was made in is what its attacker is in now.
        let attributes = definition.attributes.made_in(attacking.state_type());
        hit.hit_by.iter().all(|slot| attributes.shares_with(slot.attributes))
    }

    /// What a hit's flags are matched against.
    pub(crate) fn hit_target(&self, target: usize) -> HitTarget {
        let player = &self.players[target];
        HitTarget {
            state_type: player.state_type(),
            being_hit: player.move_type() == MoveType::BeingHit,
            falling: player.get_hit.fall,
            guarding: player.guarding,
        }
    }

    /// Whether `attacker`'s attack gets past `target`'s, when each can hit the other on this tick.
    ///
    /// The higher `priority` gets past the lower, whatever their classes. At equal ones, as the
    /// documentation's table says, `Hit` gets past `Hit` and `Miss`, and nothing else gets past
    /// anything. An attack that doesn't stays on.
    ///
    /// Two throws of class `Hit` would go to the lower `ID` every time, as the first to land puts
    /// its thrower out of the other's reach. So chance decides whether the first one tried lands,
    /// and when it doesn't, the other does. The same goes for a `hitonce` attack tried before a
    /// throw. Nothing is drawn from the fight's generator for any other pair. Follows Ikemen-GO.
    fn gets_past(&mut self, attacker: usize, target: usize) -> bool {
        let (attacking, attacked) = (&self.players[attacker], &self.players[target]);
        let (Some(attack), Some(other)) = (&attacking.attack.definition, &attacked.attack.definition) else {
            return true;
        };
        if attack.priority != other.priority {
            return attack.priority > other.priority;
        }
        match (attack.priority_class, other.priority_class) {
            (PriorityClass::Hit, PriorityClass::Miss) => true,
            (PriorityClass::Hit, PriorityClass::Hit) => {
                let is_tried_first = attacking.id() < attacked.id();
                let other_protects = other.attributes.is_throw() && throw_protection(other) > 0;
                let left_to_chance = is_tried_first && attack.hit_once && other_protects;
                !left_to_chance || self.random.new_int(0, 1) == 1
            }
            _ => false,
        }
    }

    /// Applies what the check found: reversals first, which stop the attacks they reverse, then
    /// the hits, once it is decided which of the attacks that meet get past the other
    /// ([`gets_past`](Self::gets_past)). Both are tried in the order [`landing_order`] gives.
    /// Follows Ikemen-GO.
    pub(crate) fn resolve_hits(&mut self) {
        let mut attackers_credited: SlotFlags = [false; MOST_PLAYER_SLOTS];
        let players: &PlayerSlots = self.players;
        self.hit_check
            .reversals
            .sort_unstable_by(|first, second| landing_order(players, *first, *second));
        for index in 0..self.hit_check.reversals.len() {
            let Contact { attacker, target } = self.hit_check.reversals[index];
            if self.try_reversal(attacker, target) {
                attackers_credited[attacker] = true;
            }
        }
        self.hit_check.landing.clear();
        for index in 0..self.hit_check.hits.len() {
            let Contact { attacker, target } = self.hit_check.hits[index];
            if !self.can_hit(attacker, target) {
                continue;
            }
            let both_ways = self
                .hit_check
                .hits
                .iter()
                .any(|other| other.attacker == target && other.target == attacker)
                && self.can_hit(target, attacker);
            if both_ways && !self.gets_past(attacker, target) {
                continue;
            }
            self.hit_check.landing.push(Contact { attacker, target });
        }
        let players: &PlayerSlots = self.players;
        self.hit_check
            .landing
            .sort_unstable_by(|first, second| landing_order(players, *first, *second));
        for index in 0..self.hit_check.landing.len() {
            let contact = self.hit_check.landing[index];
            let attacker = contact.attacker;
            // An attack `hitonce` spent on an earlier target this tick reaches no other.
            if !self.players[attacker].attack.active {
                continue;
            }
            let Some(definition) = self.players[attacker].attack.definition else {
                continue;
            };
            if self.land(contact, definition) == Landed::Hit {
                attackers_credited[attacker] = true;
            }
        }
        for (attacker, credited) in attackers_credited.into_iter().enumerate() {
            if credited {
                // `HitCount` goes up once a tick however many it hit.
                let numbers = self.players[attacker]
                    .attack
                    .definition
                    .map_or(0, |definition| definition.number_of_hits);
                let cells = &mut self.players[attacker].cells;
                cells[cell::HIT_COUNT] = cells[cell::HIT_COUNT].saturating_add(numbers);
            }
        }
    }

    /// One attack of a player's that landed, as `definition` says. A `hitonce` attack is spent
    /// by whatever it does. Follows Ikemen-GO.
    fn land(&mut self, contact: Contact, definition: HitDefinition) -> Landed {
        let Contact { attacker, target } = contact;
        let landing = Landing {
            attacker,
            target,
            definition,
            projectile: None,
        };
        let attack_multiplier = self.players[attacker].attack.attack_multiplier;
        let landed = self.apply_landing(&landing, attack_multiplier);
        if landed != Landed::Missed && definition.hit_once {
            self.players[attacker].attack.active = false;
        }
        landed
    }

    /// What an attack that landed does, a player's or a projectile's alike: a guard, a hit, one a
    /// `HitOverride` takes, or nothing when a rule keeps it off. Its damage is scaled by
    /// `attack_multiplier`, the attacker's as it lands, and the target's defence together. Follows
    /// Ikemen-GO. Authors describe the multiplier as the one it had when the `HitDef` ran, and a
    /// guard's damage as not scaled by it: <https://w.atwiki.jp/mugencns/pages/237.html>.
    ///
    /// It misses a target that can't be hit for a while, as an earlier landing of the same tick can
    /// leave it: a throw both its sides, a reversal the reversed. One with `p1stateno` misses when
    /// its attacker, or its projectile's owner, was hit this tick. It misses a target whose own
    /// attack landed first and took it to its `p1stateno` this tick, unless both run one player's
    /// states. It misses a target a throw hit this tick, and, with `p2stateno`, one another's hit
    /// put in its own `p2stateno` this tick, unless it runs the states of the attack's player. A
    /// projectile misses both of those whatever it says and whose states they are. A matching
    /// `HitOverride` takes it as a hit, in the air with `forceair`, and makes a player's attack
    /// with `p1stateno` or `p2stateno` miss. An attack guarded the right way goes by `guard.kill`,
    /// one an override takes too. A throw keeps its attacker from being hit for a while however it
    /// lands, and whom it hits, a projectile's and an override's too, when it isn't guarded
    /// ([`throw_protection`]). A guard that would take the last life is a hit instead, with
    /// `guard.kill`, and the knockout is a cheese win. Helpers are knocked out as any player is.
    pub(crate) fn apply_landing(&mut self, landing: &Landing, attack_multiplier: f32) -> Landed {
        let Landing {
            attacker,
            target,
            definition,
            projectile,
        } = *landing;
        if self.players[target].get_hit.unhittable_time > 0 {
            return Landed::Missed;
        }
        let from_projectile = projectile.is_some();
        let target_hit_this_tick = self.hit_check.was_hit_this_tick(target);
        if definition.attacker_state.is_some() && self.hit_check.was_hit_this_tick(attacker) {
            return Landed::Missed;
        }
        let hit = &self.players[target];
        if target_hit_this_tick && hit.get_hit.attributes.is_throw() {
            return Landed::Missed;
        }
        let runs_other_states = from_projectile || hit.state_owner != definition.state_owner;
        let keeps_off = !target_hit_this_tick || from_projectile || definition.target_state.is_some();
        if keeps_off && runs_other_states && self.hit_check.was_put_in_a_state(target) {
            return Landed::Missed;
        }
        let attributes = if from_projectile {
            definition.attributes
        } else {
            definition.attributes.made_in(self.players[attacker].state_type())
        };
        let hit_override = hit
            .hit_overrides
            .iter()
            .copied()
            .find(|slot| slot.is_on() && slot.attributes.shares_with(attributes));
        if hit_override.is_some()
            && !from_projectile
            && (definition.attacker_state.is_some() || definition.target_state.is_some())
        {
            return Landed::Missed;
        }
        let overridden = hit_override.is_some();
        let guards_right = hit.guarding
            && !self.players[attacker].assertions.contains(Assertion::Unguardable)
            && (!target_hit_this_tick || hit.get_hit.guarded)
            && definition.guard_flags.lets_guard(self.hit_target(target));
        let mut kill = definition.kill;
        let mut guards = false;
        let mut guard_knocks_out = false;
        if guards_right {
            kill = definition.guard_kill;
            if !overridden {
                guard_knocks_out = self.guard_takes_last_life(target, &definition, attack_multiplier);
                guards = !guard_knocks_out;
            }
        }
        let forced_air = hit_override.is_some_and(|slot| slot.force_air);
        let state_type = if forced_air {
            StateType::Air
        } else {
            self.players[target].state_type()
        };
        let hit_type = if state_type == StateType::Air {
            definition.air_type
        } else {
            definition.ground_type
        };
        let of_no_type = hit_type == HitType::None;

        // What any that lands writes, of no type too.
        self.set_sprite_priorities(landing);
        let attacker_id = self.players[attacker].cells[cell::ID];
        let target_id = self.players[target].cells[cell::ID];
        let get_hit = &mut self.players[target].get_hit;
        get_hit.attacker_id = attacker_id;
        get_hit.hit_id = definition.id;
        get_hit.ground_type = definition.ground_type.number();
        get_hit.air_type = definition.air_type.number();
        get_hit.hit_type = hit_type.number();
        if !from_projectile {
            self.record_reach(attacker, target);
            if definition.attributes.is_throw() {
                self.players[attacker].get_hit.unhittable_time = throw_protection(&definition);
            }
        }
        // The attacker's own hold on a target it had ends. A helper that holds itself to an
        // attacker that didn't have it as a target goes on being held. Follows Ikemen-GO.
        if !of_no_type && self.holder_of_target(target) == Some(attacker) {
            self.end_hold(attacker, target);
        }
        if !overridden {
            if !from_projectile && definition.hit_once {
                self.drop_targets_but(attacker, target_id);
            }
            if from_projectile {
                self.add_target_once(attacker, target);
            } else {
                self.add_target(attacker, target);
            }
        }
        let was_falling = self.players[target].get_hit.fall;

        if guards && of_no_type {
            self.guard_of_no_type(landing);
            return Landed::Guarded;
        }
        if guards {
            let damage = self.damage_taken(target, definition.guard_damage, attack_multiplier, kill);
            self.guard(landing, damage, attributes);
            self.push_attacker_from_corner(landing);
            self.hit_check.mark_hit_this_tick(target, false);
            return Landed::Guarded;
        }
        let direction = self.hit_direction(landing);
        if of_no_type {
            self.land_of_no_type(landing, direction, was_falling, hit_override);
            return Landed::Hit;
        }
        let player = &self.players[target];
        let kill = kill || player.get_hit.damage >= player.life();
        let damage = self.damage_taken(target, definition.damage, attack_multiplier, kill);
        let player = &self.players[target];
        let knocks_out =
            player.get_hit.damage.saturating_add(damage) >= player.life() && (kill || player.cells[cell::ALIVE] == 0);
        self.hit(landing, damage, knocks_out, hit_override, attributes, direction);
        if knocks_out && self.round.is_open() {
            self.mark_knock_out(Some(attacker), target, attributes);
            let side = self.players[attacker].side;
            let knocked_out = &self.players[target];
            let first_fall = knocked_out.helper.is_none() && knocked_out.cells[cell::ALIVE] != 0;
            if guard_knocks_out && first_fall && side != knocked_out.side {
                self.mark_win(side, WinIcon::Cheese);
            }
        }
        self.credit_hit(landing, overridden);
        if definition.attributes.is_throw() {
            self.players[target].get_hit.unhittable_time = throw_protection(&definition);
        }
        if self.is_like_a_player(target) {
            self.add_power(target, definition.give_power[0]);
        }
        if !overridden {
            let get_hit = &mut self.players[target].get_hit;
            get_hit.received_hits = get_hit.received_hits.saturating_add(definition.number_of_hits);
        }
        self.take_palette_effect_and_shake(landing, overridden);
        self.show_spark(landing, definition.spark, definition.spark_position);
        self.play_hit_sound(attacker, target, definition.hit_sound);
        if !overridden {
            self.turn_attacker(landing, direction);
            self.pay_juggle(landing, was_falling);
            self.after_hit(landing);
            self.push_attacker_from_corner(landing);
        }
        let put_in_state = !overridden && definition.target_state.is_some();
        self.hit_check.mark_hit_this_tick(target, put_in_state);
        Landed::Hit
    }

    /// Whether a guard of `definition` would take the last of `target`'s life, so it is a hit
    /// instead: not while `NoKO` keeps everyone standing or in a demo. Earlier hits of the tick
    /// don't count. Follows Ikemen-GO, helpers as any player.
    pub(crate) fn guard_takes_last_life(
        &self,
        target: usize,
        definition: &HitDefinition,
        attack_multiplier: f32,
    ) -> bool {
        if self.rules.demo || self.assertions.contains(Assertion::NoKo) {
            return false;
        }
        let player = &self.players[target];
        let taken = damage_against(
            definition.guard_damage,
            attack_multiplier * self.damage_multiplier(target),
            Life {
                current: player.life(),
                pending_damage: 0,
            },
            definition.guard_kill,
        );
        player.life() <= taken
    }

    /// The pause a `pausetime` of `written` gives when an attack of `attacker`'s lands, by the
    /// rules `attacker`'s character is made for (see [`pause_given`]). It is the attacker's own
    /// pause, or a projectile's, and for a reversal the reversed player's too; the target's
    /// shake isn't one of them.
    pub(crate) fn pause_of(&self, attacker: usize, written: i32) -> i32 {
        pause_given(written, self.character_of(attacker).plays_by_older_rules())
    }

    /// The player in `slot` stands in its hit pause for the `pause` ticks after this one, whatever
    /// it had left of another: `HitPauseTime` is that and one more, which goes as this tick counts
    /// down. One a pause of the fight stops spends none until it runs, the one more included.
    /// Follows Ikemen-GO.
    fn start_hit_pause(&mut self, slot: usize, pause: i32) {
        self.players[slot].cells[cell::HIT_PAUSE_TIME] = pause.saturating_add(1);
    }

    /// One struck while a pause of the fight is in force moves through it for at least the ticks it
    /// shakes, by a hit or a guard, a player's or a projectile's, then stands still again. Follows
    /// Ikemen-GO, and is what authors found: <https://w.atwiki.jp/mugencns/pages/237.html>. A pause that only
    /// starts on this tick gives none. A helper's move time below 0, which never ends, stays: our
    /// own rule, where Ikemen-GO ends it with the shake.
    fn move_while_shaken(&mut self, slot: usize) {
        let Some(kind) = self.pauses.in_force else {
            return;
        };
        let player = &mut self.players[slot];
        let shake_time = player.get_hit.shake_time;
        let left = player.move_times.in_kind_mut(kind);
        if *left >= 0 {
            *left = (*left).max(shake_time);
        }
    }

    /// What damage `target` takes is multiplied by now, before what attacks it.
    fn damage_multiplier(&self, target: usize) -> f32 {
        let player = &self.players[target];
        player
            .get_hit
            .damage_multiplier(player.move_type() == MoveType::BeingHit)
    }

    /// Damage `target` takes from `damage`, as [`damage_against`] works it out from its life,
    /// the attack's multiplier and its defence together, and what this tick's earlier hits
    /// already take.
    pub(crate) fn damage_taken(&self, target: usize, damage: i32, attack_multiplier: f32, kill: bool) -> i32 {
        let player = &self.players[target];
        damage_against(
            damage,
            attack_multiplier * self.damage_multiplier(target),
            Life {
                current: player.life(),
                pending_damage: player.get_hit.damage,
            },
            kill,
        )
    }

    /// `p1sprpriority` on a player's attacker, not on a projectile's owner, and `p2sprpriority`
    /// on whom it hits.
    pub(crate) fn set_sprite_priorities(&mut self, landing: &Landing) {
        if landing.projectile.is_none() {
            self.players[landing.attacker].sprite_priority = landing.definition.attacker_sprite_priority;
        }
        self.players[landing.target].sprite_priority = landing.definition.target_sprite_priority;
    }

    /// That `attacker`'s attack, its own and not a projectile's, has reached `target`: hit,
    /// guarded, taken by a `HitOverride` or reversed. It reaches it no more.
    ///
    /// Follows Ikemen-GO, which adds the target to a list kept for the tick and joins it to the
    /// attack's own once every hit of the tick is found, so that the order players are checked
    /// in decides nothing. Here every hit of a tick is decided before any lands (see
    /// [`resolve_hits`](Self::resolve_hits)), and nothing decided afterwards in the tick reads
    /// the record, so it is written as the attack lands, to the same end.
    fn record_reach(&mut self, attacker: usize, target: usize) {
        let id = self.players[target].cells[cell::ID];
        self.players[attacker].attack.reach(id);
        let get_hit = &mut self.players[target].get_hit;
        get_hit.times_reached = get_hit.times_reached.wrapping_add(1);
    }

    /// Adds `target` to `attacker`'s targets, after the others, with the attacker's `airjuggle`
    /// points to take. Whom its attack reached is kept apart ([`record_reach`](Self::record_reach)):
    /// a `HitOverride` that takes a hit makes no target, though the attack reached it.
    pub(crate) fn add_target(&mut self, attacker: usize, target: usize) {
        let air_juggle = self.character_of(attacker).constants.air_juggle;
        let id = self.players[target].cells[cell::ID];
        self.players[attacker].attack.add_target(id, air_juggle);
    }

    /// What a hit that finds its target falling, or leaves it falling, a knockout among them,
    /// costs of what juggles it can take from the attacker: the state's `juggle`, or a
    /// projectile's `air.juggle`. Unless `NoJuggleCheck`. The state's cost is spent either way.
    /// Follows Ikemen-GO.
    fn pay_juggle(&mut self, landing: &Landing, was_falling: bool) {
        let Landing {
            attacker,
            target,
            projectile,
            ..
        } = *landing;
        if !was_falling && !self.players[target].get_hit.fall {
            return;
        }
        if let Some(origin) = projectile {
            self.pay_projectile_juggle(attacker, target, origin.air_juggle);
            return;
        }
        let attack = &self.players[attacker].attack;
        let cost = attack.juggle;
        if !self.players[attacker].assertions.contains(Assertion::NoJuggleCheck) {
            let id = self.players[target].cells[cell::ID];
            if let Some(entry) = self.players[attacker].attack.target_mut(id) {
                entry.juggle_points -= cost;
            }
        }
        self.players[attacker].attack.juggle = 0;
    }

    /// Every target of the player in `slot` goes, and those it holds fall.
    pub(crate) fn release_targets(&mut self, slot: usize) {
        self.let_held_targets_fall(slot);
        self.players[slot].attack.targets.clear();
    }

    /// Every target of the player in `slot` but the one with `kept` goes. One it held is let go of,
    /// and stays in the state it is in. Follows Ikemen-GO, and what authors found of `hitonce`:
    /// <https://w.atwiki.jp/mugencns/pages/29.html>.
    fn drop_targets_but(&mut self, slot: usize, kept: i32) {
        for index in 0..self.players[slot].attack.targets.len() {
            let id = self.players[slot].attack.targets[index].id;
            let Some(held) = self.player_with_id(id).filter(|_| id != kept) else {
                continue;
            };
            if self.holder_of_target(held) == Some(slot) {
                self.end_hold(slot, held);
            }
        }
        self.players[slot].attack.targets.retain(|target| target.id == kept);
    }

    /// The targets the player in `slot` holds are let go of and fall in their own states, helpers
    /// too, those on the last tick of their hold as well, whatever state they are in. They stay
    /// targets: they go once they stop being hit. Follows Ikemen-GO, where a player lets go as it is
    /// hit and as it guards. A hold without end ends too, our own rule: Ikemen-GO goes on with it,
    /// and authors found that one that is attacked loses the target altogether:
    /// <https://w.atwiki.jp/mugencns/pages/29.html>.
    ///
    /// Being hit costs a player none of its targets, so two players whose attacks land on each other
    /// on one tick each have the other as a target. Follows Ikemen-GO, and what its authors report:
    /// <https://github.com/ikemen-engine/Ikemen-GO/issues/1148>.
    fn let_held_targets_fall(&mut self, slot: usize) {
        for index in 0..self.players[slot].attack.targets.len() {
            let id = self.players[slot].attack.targets[index].id;
            let Some(held) = self.player_with_id(id) else {
                continue;
            };
            if self.holder_of_target(held) != Some(slot) {
                continue;
            }
            self.end_hold(slot, held);
            self.players[held].state_owner = self.players[held].character;
            self.change_state(held, RELEASED_STATE);
        }
    }

    /// Whether `slot` plays like a player: a root player, or a helper of `helpertype = player`.
    fn is_like_a_player(&self, slot: usize) -> bool {
        self.players[slot].helper.is_none_or(|helper| helper.is_player_type())
    }

    /// Plays a hit's sound, on the attacker's channels, from where the target is, following it.
    /// Follows Ikemen-GO, whose hit sounds come from the one hit.
    fn play_hit_sound(&mut self, attacker: usize, target: usize, sound: Option<HitSound>) {
        let Some(sound) = sound else {
            return;
        };
        let x = self.screen_x_from(target, 0.0);
        let source = self.sound_from_player(target, 0.0);
        self.request_sound(
            attacker,
            sound.from_fight,
            sound.sound,
            FULL_VOLUME_SCALE,
            x,
            |request| {
                request.source = source;
            },
        );
    }

    /// Shows a spark where a hit lands, `offset` being its `sparkxy`. Across, it is at an edge
    /// of the target: its front when what strikes faces another way than the target, its back
    /// when they face the same way, then `sparkxy`'s `x` back along what strikes. Up, it is
    /// where what strikes is, then `sparkxy`'s `y`. What strikes is the attacker, or the
    /// projectile. Follows Ikemen-GO.
    pub(crate) fn show_spark(&mut self, landing: &Landing, spark: Spark, offset: GameVector) {
        if spark.number == NO_SPARK {
            return;
        }
        let Landing {
            attacker,
            target,
            projectile,
            ..
        } = *landing;
        let striking = self.striking_facing(landing);
        let hit = &self.players[target];
        let (front, back) = if hit.state_type() == StateType::Air {
            (hit.size.air_front, hit.size.air_back)
        } else {
            (hit.size.ground_front, hit.size.ground_back)
        };
        let edge = if striking != hit.facing { front } else { back } as f64 * self.scale_of(target);
        let height = projectile.map_or(self.players[attacker].position.y, |origin| origin.position.y);
        let position = GameVector::new(
            hit.position.x + edge * hit.facing.sign() as f64 - offset.x * striking.sign() as f64,
            height + offset.y,
        );
        let facing = self.players[attacker].facing;
        self.add_spark(attacker, position, facing, spark);
    }

    /// Adds a spark of `attacker`'s, or the fight's, among the explods, when there is room for
    /// one more and its action is there.
    fn add_spark(&mut self, attacker: usize, position: GameVector, facing: Facing, spark: Spark) {
        let (animations, scale) = if spark.from_character {
            let character = self.players[attacker].character;
            (ExplodAnimations::Character(character), self.scale_of(attacker))
        } else {
            // The fight's own are in its motif's units.
            (ExplodAnimations::Fight, self.effects_scale())
        };
        let file = match animations {
            ExplodAnimations::Fight => &self.data.fight_screen.effects,
            ExplodAnimations::Character(character) => &self.data.characters[character].animations,
        };
        let Some(index) = file.index_of(spark.number) else {
            return;
        };
        let action_time = file.at(index).total_time_or_never();
        self.add_explod(Explod::hit_spark(
            animations,
            index,
            action_time,
            position,
            facing,
            scale,
        ));
    }

    /// What a guard does: the target shakes in a guarding state, then is pushed back. Both sides
    /// get the guard's power, the guard spark shows and its sound plays, and a player's attacker
    /// pauses for `guard.pausetime` ([`pause_of`](Self::pause_of)). On the ground it takes
    /// `guard.hittime`, `guard.slidetime`, `guard.velocity` and `guard.ctrltime`, in the air
    /// `guard.hittime`, `guard.slidetime`, `airguard.velocity` and `airguard.ctrltime`. It
    /// doesn't fall, and `mindist`, `maxdist` and `snap` move it, up and down only in the air.
    /// Every guard starts a combo on the target again, which the life bar shows from. Follows
    /// Ikemen-GO.
    pub(crate) fn guard(&mut self, landing: &Landing, damage: i32, attributes: HitAttributes) {
        let Landing {
            attacker,
            target,
            definition,
            projectile,
            ..
        } = *landing;
        let direction = self.striking_facing(landing).sign() as f64;
        let origin = projectile.map_or(self.players[attacker].position, |origin| origin.position);
        let attacker_id = self.players[attacker].cells[cell::ID];
        self.let_held_targets_fall(target);
        let player = &mut self.players[target];
        let in_air = player.state_type() == StateType::Air;
        let state_type = player.state_type();
        let place = distance_place(
            DistanceLimits::of(&definition),
            origin,
            player.position,
            direction,
            in_air,
        );
        let get_hit = &mut player.get_hit;
        get_hit.attacker_id = attacker_id;
        get_hit.attributes = attributes;
        get_hit.hit_id = definition.id;
        get_hit.y_acceleration = definition.y_acceleration;
        get_hit.guarded = true;
        get_hit.shake_time = definition.guard_pause_time[1].max(0);
        get_hit.hit_time = definition.guard_hit_time.max(0);
        get_hit.slide_time = definition.guard_slide_time;
        if in_air {
            get_hit.control_time = definition.air_guard_control_time;
            get_hit.velocity = screen_velocity(definition.air_guard_velocity, direction);
            get_hit.corner_push = definition.air_guard_corner_push;
        } else {
            get_hit.control_time = definition.guard_control_time;
            get_hit.velocity = GameVector::new(-definition.guard_velocity * direction, 0.0);
            get_hit.corner_push = definition.guard_corner_push;
        }
        get_hit.fall = false;
        get_hit.fall_time = 0;
        get_hit.velocity_added = GameVector::ZERO;
        get_hit.animation_type = animation_type_shown(&definition, false, in_air, get_hit.velocity.y).number();
        get_hit.offset = place.offset_from(player.position);
        get_hit.damage = get_hit.damage.saturating_add(damage);
        get_hit.combos_started = get_hit.combos_started.wrapping_add(1);
        swap_heights_from_behind(get_hit, player.facing, direction);
        let state = match state_type {
            StateType::Standing => GUARD_SHAKE_STATES[0],
            StateType::Crouching => GUARD_SHAKE_STATES[1],
            _ => GUARD_SHAKE_STATES[2],
        };
        self.move_while_shaken(target);
        self.enter_own_hit_state(target, state);
        self.snap(landing, place, in_air);
        // What `HitShakeOver`, `HitOver`, `HitFall` and `CanRecover` read follows the guard from
        // the guard state's first tick.
        self.players[target].refresh_hit_cells();
        self.add_power(attacker, definition.get_power[1]);
        if self.is_like_a_player(target) {
            self.add_power(target, definition.give_power[1]);
        }
        self.show_spark(landing, definition.guard_spark, definition.spark_position);
        self.play_hit_sound(attacker, target, definition.guard_sound);
        if projectile.is_none() {
            let pause = self.pause_of(attacker, definition.guard_pause_time[0]);
            self.start_hit_pause(attacker, pause);
            let attacking = &mut self.players[attacker];
            attacking.cells[cell::MOVE_HIT] = 0;
            attacking.cells[cell::MOVE_CONTACT] = 1;
            attacking.cells[cell::MOVE_GUARDED] = 1;
        }
    }

    /// A guard of an attack of no type for how the target stands: the guard spark and sound, and the
    /// attacker's pause of `guard.pausetime`. It isn't a contact, and the target takes nothing and
    /// stays in its state. Follows Ikemen-GO.
    fn guard_of_no_type(&mut self, landing: &Landing) {
        let Landing {
            attacker,
            target,
            definition,
            projectile,
            ..
        } = *landing;
        self.show_spark(landing, definition.guard_spark, definition.spark_position);
        self.play_hit_sound(attacker, target, definition.guard_sound);
        if projectile.is_none() {
            let pause = self.pause_of(attacker, definition.guard_pause_time[0]);
            self.start_hit_pause(attacker, pause);
        }
    }

    /// Moves a player into a state a hit chooses, out of control and being hit.
    fn enter_hit_state(&mut self, slot: usize, state: i32) {
        self.change_state(slot, state);
        let player = &mut self.players[slot];
        player.cells[cell::MOVE_TYPE] = cell::move_type_number(MoveType::BeingHit);
        player.cells[cell::CONTROL] = 0;
    }

    /// The same, in the player's own states.
    fn enter_own_hit_state(&mut self, slot: usize, state: i32) {
        self.players[slot].state_owner = self.players[slot].character;
        self.enter_hit_state(slot, state);
    }

    /// What a hit does to its target: what it keeps of the hit, where it goes, how it moves.
    /// `knocks_out` when it takes the last of its life; `hit_override` when one took it, which
    /// sends it to the override's state, as if in the air with `forceair`. `direction` is the
    /// way what strikes faces. What the attacker gets is [`credit_hit`](Self::credit_hit)'s.
    /// Follows Ikemen-GO:
    ///
    /// - The target's voice stops, and it lets go of what it holds.
    /// - In the air it takes `air.hittime` as its stun and its control time, `air.velocity`,
    ///   and falls with `air.fall`. Lying down it takes `down.hittime` and falls with `fall`;
    ///   on the ground `down.velocity`, which without `down.bounce` leaves no bounce, and above
    ///   it `air.velocity`. Otherwise it takes `ground.velocity` and falls with `fall`; a fall
    ///   that doesn't lift gets a little lift, and one that lifts takes `air.hittime`, else
    ///   `ground.hittime`. `ground.slidetime` is its slide every time. The stun lasts as long
    ///   as written, as authors counted:
    ///   <https://mugenguild.com/forum/topics/trying-apply-proper-hit-stun-and-guard-stun-get-proper-frame-advantages-178274.msg2324564.html#msg2324564>.
    ///   Ikemen-GO adds a tick, to make up for a player being able to guard a tick sooner there
    ///   ([`update_guard_flag`](Self::update_guard_flag)).
    /// - Its hit count goes on while it is being hit or was hit this tick, after a hit that
    ///   wasn't guarded; else it starts again. A hit on one not being hit starts a combo.
    /// - A falling hit shows the fall's animation type, one in the air the air's, and on the
    ///   ground a knock back, up or diagonal up that doesn't lift shows as hard.
    /// - A knockout falls, and a root player is thrown harder.
    /// - Hit from behind, high shows as low and low as high.
    pub(crate) fn hit(
        &mut self,
        landing: &Landing,
        damage: i32,
        knocks_out: bool,
        hit_override: Option<HitOverrideSlot>,
        attributes: HitAttributes,
        direction: f64,
    ) {
        let Landing {
            attacker,
            target,
            definition,
            projectile,
            ..
        } = *landing;
        let reference = self.data.game_width as f64 / REFERENCE_GAME_WIDTH;
        let lie_down_time = self.character_of(target).constants.lie_down_time;
        let attacker_id = self.players[attacker].cells[cell::ID];
        let origin = projectile.map_or(self.players[attacker].position, |origin| origin.position);
        let in_combo = (self.players[target].move_type() == MoveType::BeingHit
            || self.hit_check.was_hit_this_tick(target))
            && !self.players[target].get_hit.guarded;
        let no_knock_out = self.rules.demo || self.assertions.contains(Assertion::NoKo);
        let forced_air = hit_override.is_some_and(|slot| slot.force_air);
        self.stop_sounds(StoppedSounds::Channel(FightSoundChannel {
            player: PlayerInSlot::of(self.players, target),
            number: VOICE_CHANNEL,
        }));
        self.let_held_targets_fall(target);
        let player = &mut self.players[target];
        let actual_state_type = player.state_type();
        let state_type = if forced_air { StateType::Air } else { actual_state_type };
        let in_air = state_type == StateType::Air;
        let on_ground = player.position.y == 0.0;
        let was_being_hit = player.move_type() == MoveType::BeingHit;
        let root = player.helper.is_none();
        let place = distance_place(
            DistanceLimits::of(&definition),
            origin,
            player.position,
            direction,
            true,
        );
        let get_hit = &mut player.get_hit;
        get_hit.attacker_id = attacker_id;
        get_hit.attributes = attributes;
        get_hit.hit_id = definition.id;
        get_hit.y_acceleration = definition.y_acceleration;
        if definition.force_no_fall {
            get_hit.fall = false;
        }
        get_hit.guarded = false;
        get_hit.shake_time = definition.pause_time[1].max(0);
        get_hit.slide_time = definition.ground_slide_time;
        get_hit.fall_velocity_x = definition.fall_velocity_x.unwrap_or(KEEP_FALL_VELOCITY);
        get_hit.fall_velocity_y = definition.fall_velocity_y;
        get_hit.fall_recover = definition.fall_recover;
        get_hit.fall_recover_time = definition.fall_recover_time;
        get_hit.fall_damage = definition.fall_damage;
        get_hit.fall_kill = definition.fall_kill;
        get_hit.fall_shake = definition.fall_shake;
        get_hit.fall_time = 0;
        get_hit.velocity_added = GameVector::ZERO;
        let mut velocity;
        let hit_time;
        match state_type {
            StateType::Air => {
                hit_time = definition.air_hit_time;
                get_hit.control_time = definition.air_hit_time;
                velocity = screen_velocity(definition.air_velocity, direction);
                get_hit.fall |= definition.air_fall;
            }
            StateType::LyingDown => {
                hit_time = definition.down_hit_time;
                get_hit.control_time = definition.down_hit_time;
                get_hit.fall |= definition.fall;
                if on_ground {
                    velocity = screen_velocity(definition.down_velocity, direction);
                    if !definition.down_bounce && velocity.y != 0.0 {
                        get_hit.fall_velocity_x = KEEP_FALL_VELOCITY;
                        get_hit.fall_velocity_y = 0.0;
                    }
                } else {
                    velocity = screen_velocity(definition.air_velocity, direction);
                }
            }
            _ => {
                get_hit.control_time = definition.ground_hit_time;
                velocity = screen_velocity(definition.ground_velocity, direction);
                get_hit.fall |= definition.fall;
                if get_hit.fall && velocity.y == 0.0 {
                    velocity.y = FALLING_LIFT;
                }
                hit_time = if velocity.y != 0.0 {
                    definition.air_hit_time
                } else {
                    definition.ground_hit_time
                };
            }
        }
        get_hit.hit_time = hit_time.max(0);
        get_hit.hit_count = if in_combo { get_hit.hit_count + 1 } else { 1 };
        if get_hit.recover_time > lie_down_time || actual_state_type != StateType::LyingDown {
            get_hit.recover_time = lie_down_time;
        }
        get_hit.offset = place.offset_from(player.position);
        get_hit.damage = get_hit.damage.saturating_add(damage);
        if knocks_out {
            get_hit.fall = true;
            if root && state_type != StateType::LyingDown {
                let thrown = knock_out_velocity(velocity, !in_air, reference);
                get_hit.velocity_added = thrown - velocity;
                velocity = thrown;
            }
        }
        get_hit.velocity = velocity;
        get_hit.animation_type = animation_type_shown(&definition, get_hit.fall, in_air, velocity.y).number();
        if !was_being_hit {
            get_hit.combos_started = get_hit.combos_started.wrapping_add(1);
        }
        if hit_override.is_none() {
            // `p2facing`: towards what strikes, or away from it.
            let facing = player.facing.sign() as i32;
            let turned = match definition.target_facing.signum() {
                -1 => Some(direction as i32),
                1 => Some(-direction as i32),
                _ => None,
            };
            get_hit.next_facing = turned.filter(|turned| *turned != facing);
            get_hit.corner_push = match actual_state_type {
                StateType::Air => definition.air_corner_push,
                StateType::LyingDown => definition.down_corner_push,
                _ => definition.ground_corner_push,
            };
        }
        swap_heights_from_behind(get_hit, player.facing, direction);
        let hit_type = get_hit.hit_type;
        let state = if state_type == StateType::LyingDown && on_ground {
            LYING_HIT_STATE
        } else if hit_type == HitType::Trip.number() {
            TRIP_HIT_STATE
        } else {
            match state_type {
                StateType::Standing => STANDING_HIT_STATE,
                StateType::Crouching if definition.force_stand || (knocks_out && !no_knock_out) => STANDING_HIT_STATE,
                StateType::Crouching => CROUCHING_HIT_STATE,
                _ => AIR_HIT_STATE,
            }
        };
        self.remove_explods_on_get_hit(target);
        self.move_while_shaken(target);
        self.enter_own_hit_state(target, state);
        match hit_override {
            Some(slot) if slot.state >= 0 => self.change_state(target, slot.state),
            Some(_) => {}
            None => self.snap(landing, place, true),
        }
        self.players[target].refresh_hit_cells();
    }

    /// With `snap`'s time, the attacker holds the target where `mindist` and `maxdist` put it,
    /// on the axes they moved it on, up and down only if `vertical`, for that time from the next
    /// tick: a tick more here when the attacker runs on this one, which counts too. Follows
    /// Ikemen-GO.
    fn snap(&mut self, landing: &Landing, place: DistancePlace, vertical: bool) {
        let Landing {
            attacker,
            target,
            definition,
            ..
        } = *landing;
        if definition.snap_time == 0 {
            return;
        }
        let this_tick = (definition.snap_time > 0 && self.runs[attacker]) as i32;
        let time = HoldTime::of_controller(definition.snap_time.saturating_add(this_tick));
        let [minimum_x, minimum_y] = definition.minimum_distance;
        let offset = [
            minimum_x.filter(|_| place.x.is_some()),
            minimum_y.filter(|_| vertical && place.y.is_some()),
        ];
        self.hold_target(attacker, target, offset, time);
    }

    /// What a hit that counts gives whose attack it was: power and, unless an override took it,
    /// the combo counter, and, for a player's own attack, its pause ([`pause_of`](Self::pause_of)),
    /// its contact and its hit count.
    pub(crate) fn credit_hit(&mut self, landing: &Landing, overridden: bool) {
        let Landing {
            attacker,
            definition,
            projectile,
            ..
        } = *landing;
        self.add_power(attacker, definition.get_power[0]);
        if !overridden {
            self.count_combo_hits(attacker, definition.number_of_hits);
        }
        if projectile.is_some() {
            return;
        }
        let pause = self.pause_of(attacker, definition.pause_time[0]);
        self.start_hit_pause(attacker, pause);
        let attacking = &mut self.players[attacker];
        attacking.cells[cell::MOVE_HIT] = 1;
        attacking.cells[cell::MOVE_CONTACT] = 1;
        attacking.cells[cell::MOVE_GUARDED] = 0;
        attacking.cells[cell::UNIQUE_HIT_COUNT] =
            attacking.cells[cell::UNIQUE_HIT_COUNT].saturating_add(UNIQUE_HITS_PER_TARGET);
    }

    /// A hit's `palfx` on whom it hits, when it says one, in place of what it had.
    pub(crate) fn take_palette_effect(&mut self, target: usize, definition: &HitDefinition) {
        if let Some(effect) = definition.palette_effect {
            self.players[target].palette_effect = effect;
        }
    }

    /// A hit's `palfx` and `envshake`, unless an override took it.
    fn take_palette_effect_and_shake(&mut self, landing: &Landing, overridden: bool) {
        if overridden {
            return;
        }
        self.take_palette_effect(landing.target, &landing.definition);
        if landing.definition.shake.time > 0 {
            self.start_shake(&landing.definition.shake);
        }
    }

    /// Which way what lands faces: the projectile, or the attacker.
    fn striking_facing(&self, landing: &Landing) -> Facing {
        landing
            .projectile
            .map_or(self.players[landing.attacker].facing, |origin| origin.facing)
    }

    /// Which way what strikes faces for a hit: a projectile as it flies, an attacker as
    /// `p1getp2facing` and `p1facing` turn it. Velocities are away from it.
    fn hit_direction(&self, landing: &Landing) -> f64 {
        let Landing {
            attacker,
            target,
            definition,
            projectile,
            ..
        } = *landing;
        if let Some(origin) = projectile {
            return origin.facing.sign() as f64;
        }
        let facing = self.players[attacker].facing.sign() as f64;
        let target_facing = self.players[target].facing.sign() as f64;
        match definition.attacker_gets_target_facing.signum() {
            1 => target_facing,
            -1 => -target_facing,
            _ if definition.attacker_facing < 0 => -facing,
            _ => facing,
        }
    }

    /// The attacker turns the way the hit says, after its next states run.
    fn turn_attacker(&mut self, landing: &Landing, direction: f64) {
        if landing.projectile.is_some() {
            return;
        }
        let attacker = &mut self.players[landing.attacker];
        if direction != attacker.facing.sign() as f64 {
            attacker.get_hit.next_facing = Some(direction as i32);
        }
    }

    /// A hit of no type for how the target stands: it doesn't put the target in a hit state, and
    /// gives no pause, where the documentation says both sides pause, no power and no combo hits.
    /// It is a contact and a hit for a player's attacker, with its spark and sound, `p1facing`,
    /// `p2facing`, `palfx`, `envshake`, juggle cost, `p1stateno` and `p2stateno`. When
    /// `hit_override` took it, as when one takes a hit of a type, the turns, the juggle cost,
    /// `palfx`, `envshake` and the hit's state changes don't happen: high and low swap from behind,
    /// and the target goes to the override's state, in its own states, when it names one. Follows
    /// Ikemen-GO.
    fn land_of_no_type(
        &mut self,
        landing: &Landing,
        direction: f64,
        was_falling: bool,
        hit_override: Option<HitOverrideSlot>,
    ) {
        let Landing {
            attacker,
            target,
            definition,
            projectile,
            ..
        } = *landing;
        if projectile.is_none() {
            let cells = &mut self.players[attacker].cells;
            cells[cell::MOVE_HIT] = 1;
            cells[cell::MOVE_CONTACT] = 1;
            cells[cell::MOVE_GUARDED] = 0;
            cells[cell::UNIQUE_HIT_COUNT] = cells[cell::UNIQUE_HIT_COUNT].saturating_add(UNIQUE_HITS_PER_TARGET);
        }
        self.show_spark(landing, definition.spark, definition.spark_position);
        self.play_hit_sound(attacker, target, definition.hit_sound);
        if let Some(slot) = hit_override {
            if slot.state >= 0 {
                self.players[target].state_owner = self.players[target].character;
                self.change_state(target, slot.state);
            }
        } else {
            self.turn_attacker(landing, direction);
            let player = &mut self.players[target];
            let facing = player.facing.sign() as i32;
            let turned = match definition.target_facing.signum() {
                -1 => Some(direction as i32),
                1 => Some(-direction as i32),
                _ => None,
            };
            if let Some(turned) = turned.filter(|turned| *turned != facing) {
                player.get_hit.next_facing = Some(turned);
            }
            self.pay_juggle(landing, was_falling);
            self.take_palette_effect_and_shake(landing, false);
            self.after_hit(landing);
        }
        let player = &mut self.players[target];
        swap_heights_from_behind(&mut player.get_hit, player.facing, direction);
    }

    /// A player's attack on a player-type target pushes the attacker back from a corner by
    /// what the hit or guard says for how the target stood, in the way the attacker faces.
    /// Follows Ikemen-GO.
    fn push_attacker_from_corner(&mut self, landing: &Landing) {
        if landing.projectile.is_some() || !self.is_like_a_player(landing.target) {
            return;
        }
        let push = self.players[landing.target].get_hit.corner_push;
        let attacker = &mut self.players[landing.attacker];
        attacker.attack.corner_push = push * attacker.facing.sign() as f64;
    }

    /// What follows a hit for both sides: `p1stateno` takes the attacker, out of control, to a
    /// state of the states it ran when it fired; `p2stateno` takes the target, being hit and out
    /// of control, to a state of those states with `p2getp1state`, else of its own. Follows
    /// Ikemen-GO.
    pub(crate) fn after_hit(&mut self, landing: &Landing) {
        let Landing {
            attacker,
            target,
            definition,
            ..
        } = *landing;
        if let Some(state) = definition.attacker_state {
            let player = &mut self.players[attacker];
            player.state_owner = definition.state_owner;
            player.cells[cell::CONTROL] = 0;
            self.change_state(attacker, state);
            self.hit_check.mark_put_in_a_state(attacker);
        }
        if let Some(state) = definition.target_state {
            let player = &mut self.players[target];
            player.state_owner = if definition.target_gets_attacker_states {
                definition.state_owner
            } else {
                player.character
            };
            self.change_state(target, state);
            let player = &mut self.players[target];
            player.cells[cell::MOVE_TYPE] = cell::move_type_number(MoveType::BeingHit);
            player.cells[cell::CONTROL] = 0;
            self.hit_check.mark_put_in_a_state(target);
        }
    }

    /// A reversal of `target`'s attack by `reverser`'s `ReversalDef`, if it reverses that kind
    /// of attack. True when it did, which counts as a hit for the reverser. Follows Ikemen-GO:
    ///
    /// - The reverser gets its power, the combo hits, `MoveHit`, the pause of `pausetime`, its
    ///   spark, sound, `p1stateno`, `palfx` and `envshake`, and the target as a target.
    /// - The reversed attack can hit no more, the target gets `MoveReversed`, the reverser's
    ///   fall settings and `p2stateno`, can't be hit for `pausetime` and a tick, and pauses for
    ///   the shake of `pausetime` unless it was hit this tick.
    /// - Both pauses are a tick shorter, though never under a tick, when the reverser's character
    ///   is made for rules older than 1.0 ([`pause_of`](Self::pause_of)).
    /// - The spark is across from the reverser by its own `sparkxy`, and up from the target by
    ///   the target's attack's `sparkxy` and the reverser's.
    /// - An override of the target's that takes the reversal makes one with `p1stateno` or
    ///   `p2stateno` miss.
    fn try_reversal(&mut self, reverser: usize, target: usize) -> bool {
        let reversing = &self.players[reverser];
        let Some(definition) = reversing.attack.definition else {
            return false;
        };
        let Some(reversed) = definition.reversal_attributes else {
            return false;
        };
        if !reversing.attack.active {
            return false;
        }
        let attacked = &self.players[target];
        let Some(attack) = attacked.attack_that_can_hit() else {
            return false;
        };
        // Follows Ikemen-GO: a reversal reaches each attacker once, as any attack reaches each
        // target once, and it reverses no attack that has already reached its player.
        let reaches_again = reversing.attack.has_reached(attacked.cells[cell::ID]);
        if reaches_again || attacked.attack.has_reached(reversing.cells[cell::ID]) {
            return false;
        }
        let attack_spark_y = attack.spark_position.y;
        if !attack.attributes.made_in(attacked.state_type()).shares_with(reversed) {
            return false;
        }
        if self.hit_check.was_hit_this_tick(target) && attacked.get_hit.attributes.is_throw() {
            return false;
        }
        if definition.attacker_state.is_some() && self.hit_check.was_hit_this_tick(reverser) {
            return false;
        }
        let reversal_attributes = definition.attributes.made_in(reversing.state_type());
        let overridden = attacked
            .hit_overrides
            .iter()
            .any(|slot| slot.is_on() && slot.attributes.shares_with(reversal_attributes));
        if overridden && (definition.attacker_state.is_some() || definition.target_state.is_some()) {
            return false;
        }
        let landing = Landing {
            attacker: reverser,
            target,
            definition,
            projectile: None,
        };
        let hit_type = if attacked.state_type() == StateType::Air {
            definition.air_type
        } else {
            definition.ground_type
        };
        let target_hit_this_tick = self.hit_check.was_hit_this_tick(target);
        let lie_down_time = self.character_of(target).constants.lie_down_time;
        let reverser_id = reversing.cells[cell::ID];
        let reverser_position = reversing.position;
        let reverser_facing = reversing.facing;
        let direction = reverser_facing.sign() as f64;
        let was_falling = attacked.get_hit.fall;
        let in_air = attacked.state_type() == StateType::Air;
        let reversed_pause = self.pause_of(reverser, definition.pause_time[1]);
        let reverser_pause = self.pause_of(reverser, definition.pause_time[0]);
        self.set_sprite_priorities(&landing);

        let player = &mut self.players[target];
        player.attack.active = false;
        player.cells[cell::MOVE_REVERSED] = 1;
        player.get_hit.unhittable_time = definition.pause_time[0] + 1;
        if !target_hit_this_tick {
            self.start_hit_pause(target, reversed_pause);
        }
        let player = &mut self.players[target];
        let get_hit = &mut player.get_hit;
        get_hit.attacker_id = reverser_id;
        get_hit.attributes = definition.attributes;
        get_hit.hit_id = definition.id;
        get_hit.ground_type = definition.ground_type.number();
        get_hit.air_type = definition.air_type.number();
        get_hit.hit_type = hit_type.number();
        get_hit.fall_time = 0;
        if definition.force_no_fall {
            get_hit.fall = false;
        } else if !get_hit.fall {
            get_hit.fall = if in_air { definition.air_fall } else { definition.fall };
        }
        get_hit.fall_velocity_x = definition.fall_velocity_x.unwrap_or(KEEP_FALL_VELOCITY);
        get_hit.fall_velocity_y = definition.fall_velocity_y;
        get_hit.fall_recover = definition.fall_recover;
        get_hit.fall_recover_time = definition.fall_recover_time;
        get_hit.fall_damage = definition.fall_damage;
        get_hit.fall_kill = definition.fall_kill;
        get_hit.fall_shake = definition.fall_shake;
        get_hit.recover_time = lie_down_time;
        if !overridden {
            let facing = player.facing.sign() as i32;
            let turned = match definition.target_facing.signum() {
                -1 => Some(direction as i32),
                1 => Some(-direction as i32),
                _ => None,
            };
            if let Some(turned) = turned.filter(|turned| *turned != facing) {
                get_hit.next_facing = Some(turned);
            }
        }
        player.refresh_hit_cells();
        let target_position = player.position;

        self.add_power(reverser, definition.get_power[0]);
        if !overridden && hit_type != HitType::None {
            let get_hit = &mut self.players[target].get_hit;
            get_hit.received_hits = get_hit.received_hits.saturating_add(definition.number_of_hits);
            self.count_combo_hits(reverser, definition.number_of_hits);
        }
        if definition.spark.number != NO_SPARK {
            let position = GameVector::new(
                reverser_position.x + definition.spark_position.x * direction,
                target_position.y + attack_spark_y + definition.spark_position.y,
            );
            self.add_spark(reverser, position, reverser_facing, definition.spark);
        }
        self.play_hit_sound(reverser, target, definition.hit_sound);
        if !overridden {
            if definition.hit_once {
                let id = self.players[target].cells[cell::ID];
                self.drop_targets_but(reverser, id);
            }
            self.add_target(reverser, target);
            self.pay_juggle(&landing, was_falling);
            self.take_palette_effect_and_shake(&landing, false);
            self.after_hit(&landing);
        }
        let player = &mut self.players[target];
        swap_heights_from_behind(&mut player.get_hit, player.facing, direction);
        let reversing = &mut self.players[reverser];
        reversing.cells[cell::MOVE_HIT] = 1;
        reversing.cells[cell::MOVE_CONTACT] = 1;
        reversing.cells[cell::MOVE_GUARDED] = 0;
        reversing.cells[cell::UNIQUE_HIT_COUNT] =
            reversing.cells[cell::UNIQUE_HIT_COUNT].saturating_add(UNIQUE_HITS_PER_TARGET);
        if hit_type != HitType::None && !self.hit_check.was_hit_this_tick(reverser) {
            self.start_hit_pause(reverser, reverser_pause);
        }
        if definition.hit_once {
            self.players[reverser].attack.active = false;
        }
        self.record_reach(reverser, target);
        true
    }
}

/// The order a tick's hits, or its reversals, are tried in: by the attacker's `ID`, the lower
/// first, then, for one attacker, targets holding a `ReversalDef` first, the nearest next, then by
/// `ID`. Follows Ikemen-GO.
fn landing_order(players: &PlayerSlots, first: Contact, second: Contact) -> Ordering {
    let id = |slot: usize| players[slot].cells[cell::ID];
    let reverses = |slot: usize| holds_a_reversal(&players[slot]);
    let distance = |contact: Contact| (players[contact.target].position.x - players[contact.attacker].position.x).abs();
    id(first.attacker)
        .cmp(&id(second.attacker))
        .then_with(|| reverses(second.target).cmp(&reverses(first.target)))
        .then_with(|| distance(first).total_cmp(&distance(second)))
        .then_with(|| id(first.target).cmp(&id(second.target)))
}

/// Whether `player`'s attack is a `ReversalDef` that can still reverse.
pub(crate) fn holds_a_reversal(player: &Player) -> bool {
    player.attack.active
        && player
            .attack
            .definition
            .is_some_and(|definition| definition.reversal_attributes.is_some())
}

/// A velocity a hit gives, as it moves on the screen: what is written away from what strikes,
/// which faces `direction`.
fn screen_velocity(velocity: HitVelocity, direction: f64) -> GameVector {
    GameVector::new(-velocity.x * direction, velocity.y)
}

/// The animation type a hit shows: the fall's when it falls, the air's in the air, and on the
/// ground a knock back, up or diagonal up shows as hard when it doesn't lift. Follows
/// Ikemen-GO.
fn animation_type_shown(definition: &HitDefinition, fall: bool, in_air: bool, velocity_y: f64) -> HitAnimationType {
    if fall {
        definition.fall_animation_type
    } else if in_air {
        definition.air_animation_type
    } else if velocity_y == 0.0
        && matches!(
            definition.animation_type,
            HitAnimationType::Back | HitAnimationType::Up | HitAnimationType::DiagonalUp
        )
    {
        HitAnimationType::Hard
    } else {
        definition.animation_type
    }
}

/// Hit from behind, when the target faces the way what strikes does, high shows as low and
/// low as high, whatever the animation type. Follows Ikemen-GO.
fn swap_heights_from_behind(get_hit: &mut GetHit, target_facing: Facing, direction: f64) {
    if (target_facing.sign() < 0.0) == (direction < 0.0) {
        get_hit.ground_type = swapped_height(get_hit.ground_type);
        get_hit.air_type = swapped_height(get_hit.air_type);
    }
}

/// How a hit that knocks out throws its target, from the velocity the hit gives, on the ground
/// or in the air, `reference` being the game's width over the reference width.
/// Follows Ikemen-GO.
fn knock_out_velocity(velocity: GameVector, on_ground: bool, reference: f64) -> GameVector {
    let mut thrown = velocity;
    if on_ground && thrown.y == 0.0 {
        thrown.x *= KNOCK_OUT_GROUND_SLOWING;
    }
    if thrown.x != 0.0 {
        thrown.x += KNOCK_OUT_PUSH_X * reference * thrown.x.signum();
    }
    if thrown.y <= 0.0 {
        let least_lift = if on_ground {
            KNOCK_OUT_GROUND_LIFT
        } else {
            KNOCK_OUT_AIR_LIFT
        };
        thrown.y = (thrown.y + KNOCK_OUT_LIFT_Y * reference).min(least_lift * reference);
    }
    thrown
}

/// High for low and low for high.
fn swapped_height(height: i32) -> i32 {
    match height {
        value if value == HitType::High.number() => HitType::Low.number(),
        value if value == HitType::Low.number() => HitType::High.number(),
        value => value,
    }
}

/// `mindist` and `maxdist`, across and up, with `snap` standing for both where written.
#[derive(Clone, Copy, PartialEq, Debug)]
struct DistanceLimits {
    minimum: [Option<f64>; 2],
    maximum: [Option<f64>; 2],
}

impl DistanceLimits {
    fn of(definition: &HitDefinition) -> Self {
        Self {
            minimum: definition.minimum_distance,
            maximum: definition.maximum_distance,
        }
    }
}

/// Where `mindist`, `maxdist` and `snap` put the target, on the axes they move it on.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct DistancePlace {
    x: Option<f64>,
    y: Option<f64>,
}

impl DistancePlace {
    /// How far that is from `position`: nothing on an axis it isn't moved on.
    fn offset_from(self, position: GameVector) -> GameVector {
        GameVector::new(
            self.x.map_or(0.0, |x| x - position.x),
            self.y.map_or(0.0, |y| y - position.y),
        )
    }
}

/// Where `mindist`, `maxdist` and `snap` put a target at `target`, from what strikes at
/// `origin` facing `direction`. Across, the distance is taken along that direction, so they
/// bring back a target that crossed over; up and down only when `vertical`. `snap` already
/// stands for both distances. Follows Ikemen-GO.
fn distance_place(
    limits: DistanceLimits,
    origin: GameVector,
    target: GameVector,
    direction: f64,
    vertical: bool,
) -> DistancePlace {
    let mut place = DistancePlace::default();
    let [minimum_x, minimum_y] = limits.minimum;
    let [maximum_x, maximum_y] = limits.maximum;
    let ahead = (target.x - origin.x) * direction;
    if let Some(minimum) = minimum_x.filter(|minimum| ahead < *minimum) {
        place.x = Some(origin.x + minimum * direction);
    }
    if let Some(maximum) = maximum_x.filter(|maximum| ahead > *maximum) {
        place.x = Some(origin.x + maximum * direction);
    }
    if vertical {
        if let Some(minimum) = minimum_y.filter(|minimum| target.y < origin.y + minimum) {
            place.y = Some(origin.y + minimum);
        }
        if let Some(maximum) = maximum_y.filter(|maximum| target.y > origin.y + maximum) {
            place.y = Some(origin.y + maximum);
        }
    }
    place
}

/// The pause a `pausetime` of `written` gives when an attack lands: a tick less when the
/// attacker's character is made for rules older than 1.0, whose pauses were a tick shorter, and
/// never below none. Follows Ikemen-GO, which gives hits, guards, reversals (both sides) and
/// projectiles the same rule: its pauses count the tick of the hit, these the ticks after it, so
/// its least pause of one tick is none here.
fn pause_given(written: i32, older_rules: bool) -> i32 {
    let shorter = if older_rules { OLDER_RULES_SHORTER_PAUSE } else { 0 };
    written.saturating_sub(shorter).max(NO_PAUSE)
}

/// A target's life as a hit reaches it: what it has, and the damage this tick's earlier hits
/// already take from it, which comes off once the tick's hits are over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Life {
    pub current: i32,
    pub pending_damage: i32,
}

/// Damage a hit of `damage` takes from a target of `life`, `multiplier` being the attack's and
/// the target's defence together, so the damage is rounded once. A negative `damage` heals.
/// Follows Ikemen-GO: scaled by the multiplier, at least 1 when some is taken, no more than the
/// life, one less with `kill` off, and rounded half away from zero. With `kill` off, the hit also
/// takes no more than leaves the target a point of life once this tick's earlier hits have taken
/// theirs, and nothing when they already leave only that point. Once those earlier hits take all
/// of the life, `kill` is on, so a later hit doesn't keep the target alive.
pub(crate) fn damage_against(damage: i32, multiplier: f32, life: Life, kill: bool) -> i32 {
    if damage == 0 {
        return 0;
    }
    let kill = kill || life.pending_damage >= life.current;
    let current = life.current as f64;
    let mut taken = damage as f64 * multiplier as f64;
    if taken > 0.0 && taken < LEAST_DAMAGE {
        taken = LEAST_DAMAGE;
    }
    if taken > current {
        taken = current;
    }
    if !kill && taken >= current {
        taken = current - LEAST_DAMAGE;
    }
    let taken = taken.round() as i32;
    if kill {
        return taken;
    }
    let room = (life.current - life.pending_damage - LIFE_KILL_OFF_LEAVES).max(0);
    taken.min(room)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL_DEFENCE: f32 = 1.0;
    const TARGET_LIFE: i32 = 100;

    /// Two hits on one tick on a target of `TARGET_LIFE`: each is worked out against the life it has.
    fn second_of_two_hits(first: i32, first_kill: bool, second: i32, second_kill: bool) -> [i32; 2] {
        let mut life = Life {
            current: TARGET_LIFE,
            pending_damage: 0,
        };
        let first_taken = damage_against(first, FULL_DEFENCE, life, first_kill);
        life.pending_damage += first_taken;
        [first_taken, damage_against(second, FULL_DEFENCE, life, second_kill)]
    }

    #[test]
    fn each_hit_on_a_tick_is_held_to_the_life_the_target_has() {
        assert_eq!(
            second_of_two_hits(60, true, 60, true),
            [60, 60],
            "kill on, the second hit isn't held to the 40 the first leaves"
        );
        assert_eq!(
            second_of_two_hits(60, false, 60, false),
            [60, 39],
            "kill off, the two hits together leave a point of the life"
        );
        assert_eq!(
            second_of_two_hits(99, false, 60, false),
            [99, 0],
            "kill off takes nothing once earlier hits leave only a point"
        );
        assert_eq!(
            second_of_two_hits(60, true, 150, true),
            [60, 100],
            "no more than the life"
        );
        assert_eq!(
            second_of_two_hits(60, true, 150, false),
            [60, 39],
            "kill off leaves a point of what the first hit leaves"
        );
    }

    #[test]
    fn once_earlier_hits_take_all_the_life_a_later_one_kills() {
        assert_eq!(
            second_of_two_hits(100, true, 30, false),
            [100, 30],
            "kill off doesn't hold back a hit after one that took all"
        );
        assert_eq!(
            second_of_two_hits(100, true, 150, false),
            [100, 100],
            "kill off doesn't leave a point once the life is all taken"
        );
    }

    #[test]
    fn attack_and_defence_scale_damage_together_and_round_once() {
        let life = Life {
            current: TARGET_LIFE,
            pending_damage: 0,
        };
        // 5 × 1.3 × 0.5 is 3.25, so 3; rounding 6.5 to 7 before the defence would give 4.
        assert_eq!(damage_against(5, 1.3 * 0.5, life, true), 3);
        assert_eq!(damage_against(5, 0.5, life, true), 3, "a half rounds away from zero");
        assert_eq!(damage_against(-10, 0.5, life, true), -5, "healing is scaled alike");
    }

    const NO_LIMITS: DistanceLimits = DistanceLimits {
        minimum: [None, None],
        maximum: [None, None],
    };

    #[test]
    fn mindist_and_maxdist_bring_the_target_within_them_along_the_attackers_facing() {
        let limits = DistanceLimits {
            minimum: [Some(20.0), None],
            maximum: [Some(40.0), None],
        };
        let origin = GameVector::new(100.0, 0.0);
        let near = distance_place(limits, origin, GameVector::new(110.0, 0.0), 1.0, true);
        assert_eq!(near.x, Some(120.0));
        let far = distance_place(limits, origin, GameVector::new(150.0, 0.0), 1.0, true);
        assert_eq!(far.x, Some(140.0));
        let within = distance_place(limits, origin, GameVector::new(130.0, 0.0), 1.0, true);
        assert_eq!(within, DistancePlace::default(), "nothing moves it");
        // Crossed over behind an attacker facing right, it is brought back in front.
        let crossed = distance_place(limits, origin, GameVector::new(90.0, 0.0), 1.0, true);
        assert_eq!(crossed.x, Some(120.0));
        // Facing left, in front is to the left.
        let left = distance_place(limits, origin, GameVector::new(95.0, 0.0), -1.0, true);
        assert_eq!(left.x, Some(80.0));
        assert_eq!(
            left.offset_from(GameVector::new(95.0, 0.0)),
            GameVector::new(-15.0, 0.0)
        );
    }

    #[test]
    fn up_and_down_only_count_when_vertical() {
        let limits = DistanceLimits {
            minimum: [None, Some(-30.0)],
            maximum: [None, Some(-10.0)],
        };
        let origin = GameVector::new(0.0, 0.0);
        let high = GameVector::new(20.0, -50.0);
        assert_eq!(distance_place(limits, origin, high, 1.0, true).y, Some(-30.0));
        assert_eq!(distance_place(limits, origin, high, 1.0, false).y, None);
        let low = GameVector::new(20.0, 0.0);
        assert_eq!(distance_place(limits, origin, low, 1.0, true).y, Some(-10.0));
        assert_eq!(
            distance_place(NO_LIMITS, origin, low, 1.0, true),
            DistancePlace::default()
        );
    }

    #[test]
    fn a_hit_from_behind_swaps_high_and_low() {
        let mut get_hit = GetHit::new(60, 1.0, 1.0);
        get_hit.ground_type = HitType::High.number();
        get_hit.air_type = HitType::Low.number();
        swap_heights_from_behind(&mut get_hit, Facing::Right, -1.0);
        assert_eq!(get_hit.ground_type, HitType::High.number(), "facing each other, kept");
        swap_heights_from_behind(&mut get_hit, Facing::Right, 1.0);
        assert_eq!(get_hit.ground_type, HitType::Low.number());
        assert_eq!(get_hit.air_type, HitType::High.number());
    }

    #[test]
    fn a_velocity_as_written_moves_away_from_what_strikes() {
        let written = HitVelocity { x: -4.0, y: -3.0 };
        assert_eq!(screen_velocity(written, 1.0), GameVector::new(4.0, -3.0));
        assert_eq!(screen_velocity(written, -1.0), GameVector::new(-4.0, -3.0));
    }

    const PAUSE_TIME: i32 = 8;

    #[test]
    fn a_current_characters_attack_pauses_as_written() {
        assert_eq!(pause_given(PAUSE_TIME, false), PAUSE_TIME);
        assert_eq!(pause_given(0, false), NO_PAUSE, "no pause stays none");
    }

    #[test]
    fn an_older_characters_attack_pauses_it_a_tick_less() {
        assert_eq!(pause_given(PAUSE_TIME, true), PAUSE_TIME - 1);
        assert_eq!(pause_given(1, true), NO_PAUSE, "one tick less than one is none");
        assert_eq!(pause_given(0, true), NO_PAUSE, "no pause stays none");
    }

    #[test]
    fn a_reversal_pauses_both_sides_by_the_rule_of_a_hit() {
        let reversal_pause_time = [PAUSE_TIME, PAUSE_TIME - 2];
        for older_rules in [false, true] {
            let shorter = if older_rules { OLDER_RULES_SHORTER_PAUSE } else { 0 };
            for written in reversal_pause_time {
                assert_eq!(pause_given(written, older_rules), written - shorter);
            }
            assert_eq!(
                pause_given(0, older_rules),
                NO_PAUSE,
                "a pausetime of 0,0 freezes neither side"
            );
        }
    }

    #[test]
    fn a_negative_pause_is_none() {
        assert_eq!(pause_given(-3, false), NO_PAUSE);
        assert_eq!(pause_given(-3, true), NO_PAUSE);
    }

    #[test]
    fn some_damage_takes_at_least_a_point() {
        let life = Life {
            current: TARGET_LIFE,
            pending_damage: 0,
        };
        assert_eq!(damage_against(1, 0.1, life, true), 1);
        assert_eq!(damage_against(0, 0.1, life, true), 0);
    }

    #[test]
    fn a_knock_out_on_the_ground_slows_a_flat_hit_and_throws_it_up() {
        let thrown = knock_out_velocity(GameVector::new(4.0, 0.0), true, 1.0);
        assert!((thrown.x - (4.0 * KNOCK_OUT_GROUND_SLOWING + KNOCK_OUT_PUSH_X)).abs() < 1e-9);
        assert_eq!(thrown.y, KNOCK_OUT_GROUND_LIFT);
    }

    #[test]
    fn a_knock_out_pushes_away_whichever_way_the_hit_goes() {
        let thrown = knock_out_velocity(GameVector::new(-3.0, -8.0), true, 1.0);
        assert_eq!(thrown, GameVector::new(-5.5, -10.0), "a lifting hit keeps its speed");
        let thrown = knock_out_velocity(GameVector::new(2.0, -1.0), false, 2.0);
        assert_eq!(thrown, GameVector::new(7.0, -6.0), "in the air, scaled to the game");
    }

    #[test]
    fn a_knock_out_doesnt_slow_a_falling_hit() {
        let thrown = knock_out_velocity(GameVector::new(0.0, 3.0), true, 1.0);
        assert_eq!(
            thrown,
            GameVector::new(0.0, 3.0),
            "no push without speed, no lift going down"
        );
    }
}
