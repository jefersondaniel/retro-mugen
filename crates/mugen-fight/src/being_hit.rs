//! What the engine does by itself to players being hit and to those that hit them, around their
//! states: pauses starting, shakes and stun counting down, damage landing, falls, knockouts,
//! and holding targets.

use mugen_expressions::{cell, HitAttributes, MoveType};
use mugen_sounds::SoundId;
use mugen_states::Assertion;

use crate::fight_pause::PauseKind;
use crate::fight_tick::{FightTick, FightWorld};
use crate::hit_definition::{NO_ID, REFERENCE_GAME_WIDTH};
use crate::hit_resolution::holds_a_reversal;
use crate::player::HitOverrideSlot;
use crate::state_controllers::FULL_VOLUME_SCALE;
use crate::{is_common_guard_state, Facing, HitBySlot};

/// Tripping, and hitting the ground: each counts as a fall.
const TRIP_HIT_STATE: i32 = 5070;
const HIT_GROUND_STATE: i32 = 5100;
const LYING_DOWN_STATE: i32 = 5110;
const GETTING_UP_STATE: i32 = 5120;
/// Being knocked out, lying dead.
pub(crate) const KNOCKED_OUT_STATE: i32 = 5150;
/// Where a root player killed while not being hit is sent: flying back, hit. Follows Ikemen-GO.
const KILLED_STATE: i32 = 5030;
/// The sound of a knockout, from the player's own sounds.
const KNOCK_OUT_SOUND: SoundId = SoundId::new(11, 0);
/// What a corner push keeps of itself each tick. Follows Ikemen-GO.
const CORNER_PUSH_DECAY: f64 = 0.7;
/// Below this speed a corner push stops: one unit of a game of the reference width, in game
/// units once multiplied by the game's width over it. Follows Ikemen-GO.
const CORNER_PUSH_SLOWEST: f64 = 1.0;
/// A player that hit the ground more than once is out of reach of hits once it is this close
/// to getting up, as `common1.cns` says of state 5100.
const INVINCIBLE_BEFORE_GETTING_UP: i32 = 10;
/// How long that lasts at most; getting up ends it sooner. Follows Ikemen-GO.
const INVINCIBLE_LYING_TIME: i32 = 180;
/// What `defence` is written in.
const PERCENT: f32 = 100.0;
/// `Time` once the tick a state was entered on has run its states.
const ENTERED_THIS_TICK: i32 = 1;

impl FightTick<'_> {
    /// Before a player's states: `HitOverride`s run down, and a `PosFreeze` ends. Follows
    /// Ikemen-GO:
    ///
    /// - A `HitOverride` with time left counts down only on a tick out of its player's hit pause,
    ///   and goes once its time runs out. One of -1 stays until replaced.
    /// - A `PosFreeze` run in a hit pause holds its player for that pause, not for the tick after.
    pub(crate) fn begin_player_tick(&mut self, slot: usize) {
        let player = &mut self.world.players[slot];
        if !self.world.frozen[slot] {
            player.position_frozen = false;
            for hit_override in &mut player.hit_overrides {
                count_down_hit_override(hit_override);
            }
        }
    }

    /// After a player's states, on a tick it isn't frozen: what being hit counts down, damage
    /// landing, falls, getting up, a knockout, and what can hit it running out.
    pub(crate) fn after_states(&mut self, slot: usize) {
        let constants = &self.world.character_of(slot).constants;
        let (lie_down_time, defence, fall_defence) = (
            constants.lie_down_time,
            constants.defence,
            constants.fall_defence_multiplier,
        );
        let own_defence = PERCENT / defence;
        let player = &mut self.world.players[slot];
        let being_hit = player.move_type() == MoveType::BeingHit;
        let get_hit = &mut player.get_hit;
        if being_hit {
            player.position += std::mem::take(&mut get_hit.offset);
            if get_hit.shake_time > 0 {
                get_hit.shake_time -= 1;
            }
            // The stun starts counting once the shake is over, on the tick it ends.
            if get_hit.shake_time == 0 && get_hit.hit_time >= 0 {
                get_hit.hit_time -= 1;
            }
            if get_hit.fall {
                get_hit.fall_time += 1;
            }
            let damage = std::mem::take(&mut get_hit.damage);
            // A guard starts the hits it received in a combo again. Follows Ikemen-GO.
            if get_hit.guarded {
                get_hit.received_hits = 0;
            }
            if damage != 0 {
                // It may take the last of any player's life, a helper's too. Follows Ikemen-GO.
                let life = player.life().saturating_sub(damage);
                self.world.count_combo_damage(slot, damage);
                self.world.land_life(slot, life);
            }
        } else {
            // Out of being hit: what the last hit left that only counts while being hit goes.
            // Who hit it, with what, and what `DefenceMulSet` set stay. Follows Ikemen-GO.
            get_hit.damage = 0;
            get_hit.shake_time = 0;
            get_hit.defence_multiplier = own_defence;
            get_hit.fall = false;
            get_hit.fall_count = 0;
            // A hit's `id` keeps only whether it named none.
            get_hit.hit_id = if get_hit.hit_id < 0 { NO_ID } else { 0 };
            get_hit.received_hits = 0;
            get_hit.recover_time = lie_down_time;
            get_hit.fall_shake.time = 0;
        }
        let player = &mut self.world.players[slot];
        if let Some(sign) = player.get_hit.next_facing.take() {
            player.set_facing(if sign < 0 { Facing::Left } else { Facing::Right });
        }
        self.engine_states(slot, fall_defence);
        self.push_from_corner(slot);
        self.knock_out(slot);
        let player = &mut self.world.players[slot];
        for hit_by in &mut player.hit_by {
            if hit_by.time == 0 {
                *hit_by = HitBySlot::default();
            } else {
                hit_by.time -= 1;
            }
        }
        for contact in [
            cell::MOVE_HIT,
            cell::MOVE_CONTACT,
            cell::MOVE_GUARDED,
            cell::MOVE_REVERSED,
        ] {
            if player.cells[contact] != 0 {
                player.cells[contact] = player.cells[contact].saturating_add(1);
            }
        }
        player.refresh_hit_cells();
    }

    /// What the engine does by itself in some states of `common1.cns`.
    fn engine_states(&mut self, slot: usize, fall_defence: f32) {
        let player = &mut self.world.players[slot];
        let number = player.state_number();
        // `Time` has already counted this tick, so a state entered on it reads 1. Follows
        // Ikemen-GO, which looks for a fall's first tick the same way.
        let entering = player.time() == ENTERED_THIS_TICK;
        // It guards in these states whatever it holds.
        if is_common_guard_state(number) {
            player.guarding = true;
        }
        let get_hit = &mut player.get_hit;
        match number {
            // Hitting the ground, or tripping, is a fall: once, as the state starts, defence rises
            // and the fall counts. Hitting the ground after an earlier fall halves the time it
            // lies down, and once that leaves it close to getting up, nothing can hit it until it
            // does. Follows Ikemen-GO.
            HIT_GROUND_STATE | TRIP_HIT_STATE if entering => {
                get_hit.defence_multiplier *= fall_defence;
                get_hit.fall_count += 1;
                if get_hit.fall_count > 1 && number == HIT_GROUND_STATE {
                    if get_hit.recover_time > 0 {
                        get_hit.recover_time /= 2;
                    }
                    if get_hit.recover_time <= INVINCIBLE_BEFORE_GETTING_UP {
                        player.hit_by[0] = HitBySlot {
                            attributes: HitAttributes::NONE,
                            time: INVINCIBLE_LYING_TIME,
                        };
                    }
                }
            }
            // Lying down, the time to get up counts down; getting up comes with the states (see
            // [`FightTick::get_up`]). Follows Ikemen-GO.
            LYING_DOWN_STATE if get_hit.recover_time > 0 => get_hit.recover_time -= 1,
            _ => {}
        }
    }

    /// Gets a player up once its time lying down is over, right after its states have run, and
    /// true when it did: the state it gets up in runs on the same tick. Follows Ikemen-GO: only
    /// past the first tick in the lying down state, and only alive.
    pub(crate) fn get_up(&mut self, slot: usize) -> bool {
        let player = &self.world.players[slot];
        let can_get_up = player.state_number() == LYING_DOWN_STATE
            && player.time() >= 1
            && player.get_hit.recover_time <= 0
            && player.cells[cell::ALIVE] != 0;
        if can_get_up {
            self.world.change_state(slot, GETTING_UP_STATE);
        }
        can_get_up
    }

    /// A push back from hitting someone into a corner, slowing each tick until it stops. It
    /// pushes only while the player it hit is held at a screen edge, by what that player doesn't
    /// move itself, and goes once nobody it hit is being hit. A super pause holds it. Follows
    /// Ikemen-GO.
    fn push_from_corner(&mut self, slot: usize) {
        if self.world.pauses.in_force == Some(PauseKind::SuperPause) {
            return;
        }
        let push = self.world.players[slot].attack.corner_push;
        if push == 0.0 {
            return;
        }
        let Some(target) = self.world.player_hit_by(slot) else {
            self.world.players[slot].attack.corner_push = 0.0;
            return;
        };
        let slowest = CORNER_PUSH_SLOWEST * self.world.data.game_width as f64 / REFERENCE_GAME_WIDTH;
        self.world.players[slot].attack.corner_push = slowed_corner_push(push, slowest);
        let held = &self.world.players[target];
        if !held.stays_on_screen || !held.moves_camera_x {
            return;
        }
        let (left, right) = self.world.screen_room(target);
        let next = held.position.x + held.velocity.x;
        if next > left && next < right {
            return;
        }
        let moved = (kept_in_room(next, left, right) - held.position.x).abs();
        if moved < push.abs() {
            self.world.players[slot].position.x += push - push.signum() * moved;
        }
    }

    /// A player with no life left, a helper of any `helpertype` too, is knocked out, once: it is
    /// no longer alive and loses control, unless `NoKO` keeps everyone standing or the fight is a
    /// demo or one of training, which keeps everyone standing as `NoKO` does. Its knockout sound
    /// plays unless `NoKOSnd`. A root player that wasn't being hit is also sent flying back, past
    /// the state's first tick; a helper stays in its state and goes on running its states. It
    /// keeps its explods, and lets go of its targets once everyone has run. Follows Ikemen-GO.
    fn knock_out(&mut self, slot: usize) {
        let player = &self.world.players[slot];
        if player.cells[cell::ALIVE] == 0 || player.life() > 0 {
            return;
        }
        let keeps_everyone_standing = self.world.rules.demo || self.world.rules.training.is_some();
        if keeps_everyone_standing || self.world.assertions.contains(Assertion::NoKo) {
            return;
        }
        if !self.world.assertions.contains(Assertion::NoKoSound) {
            self.knock_out_sound(slot);
        }
        self.knocked_out[slot] = true;
        let player = &mut self.world.players[slot];
        player.cells[cell::ALIVE] = 0;
        player.cells[cell::CONTROL] = 0;
        let being_hit = player.move_type() == MoveType::BeingHit;
        if player.helper.is_none() && !being_hit {
            player.get_hit.fall = true;
            player.set_falling(true);
            player.state_owner = player.character;
            // Its state's clock moves on with this tick, so the state's first tick is skipped.
            self.world.change_state(slot, KILLED_STATE);
        }
    }

    /// Once everyone has run, whoever was knocked out on this tick lets go of its targets. Ikemen-GO
    /// has no such step; authors found that one that dies loses them:
    /// <https://w.atwiki.jp/mugencns/pages/29.html>. Those it holds fall, our own rule, so that none is
    /// left hanging.
    pub(crate) fn release_targets_of_those_knocked_out(&mut self) {
        for slot in 0..self.world.players.reach() {
            if self.knocked_out[slot] {
                self.world.release_targets(slot);
            }
        }
    }

    /// The sound of `slot`'s knockout.
    fn knock_out_sound(&mut self, slot: usize) {
        let x = self.world.screen_x_from(slot, 0.0);
        // It stops none of the player's sounds, and follows the player. Follows Ikemen-GO.
        self.world
            .request_sound(slot, false, KNOCK_OUT_SOUND, FULL_VOLUME_SCALE, x, |_| {});
    }
}

impl FightTick<'_> {
    /// A root player knocked out beside a partner pushes no one, and once lying knocked out
    /// leaves the screen's edges and the camera, unless its states say otherwise. Follows
    /// Ikemen-GO. Done as a tick starts, before its states.
    pub(crate) fn set_knocked_out_partner_aside(&mut self, slot: usize) {
        let player = &self.world.players[slot];
        if player.helper.is_some() || player.cells[cell::ALIVE] != 0 {
            return;
        }
        if self.world.data.teams.count_on(player.side) < 2 {
            return;
        }
        let lying = player.state_number() == KNOCKED_OUT_STATE;
        let player = &mut self.world.players[slot];
        player.pushes_players = false;
        if lying {
            player.stays_on_screen = false;
            player.moves_camera_x = false;
            player.moves_camera_y = false;
        }
    }
}

impl FightWorld<'_> {
    /// Once a tick's hits have all landed, players' and projectiles', a player that was hit or
    /// made to guard by them has no ticks left of a hit pause: neither of the one its own attack
    /// earned in them nor of one it was still in, which holds it to the end of this tick. Being
    /// hit takes its place. Follows Ikemen-GO, where being hit clears a player's hit pause,
    /// whichever order its hits and its own attack's landed in.
    pub(crate) fn keep_out_hit_pauses_of_those_hit(&mut self) {
        for index in 0..self.hit_check.hit_this_tick.len() {
            let player = &mut self.players[self.hit_check.hit_this_tick[index]];
            player.cells[cell::HIT_PAUSE_TIME] = 0;
        }
    }

    /// The last player in slot order like a player that `slot` hit and that is still being hit, by a
    /// projectile too: our own rule, where Ikemen-GO leaves those out.
    pub(crate) fn player_hit_by(&self, slot: usize) -> Option<usize> {
        let id = self.players[slot].cells[cell::ID];
        (0..self.players.reach()).rev().find(|&place| {
            let player = &self.players[place];
            player.in_use
                && player.helper.is_none_or(|helper| helper.is_player_type())
                && player.move_type() == MoveType::BeingHit
                && player.get_hit.attacker_id == id
        })
    }

    /// At the end of a tick, every attacker lets go of each target no longer being hit or lying
    /// knocked out, wherever it is in the list, and the others keep their order. An attacker
    /// holding a `ReversalDef` keeps them all. Follows Ikemen-GO.
    pub(crate) fn let_go_of_targets(&mut self) {
        for slot in 0..self.players.reach() {
            let attacker = &self.players[slot];
            if !attacker.in_use || attacker.attack.targets.is_empty() || holds_a_reversal(attacker) {
                continue;
            }
            self.keep_targets(slot, |world, target| world.is_still_hit(target.id));
        }
    }

    /// Whether the player with `id` is in the fight and still being hit, not lying knocked out.
    fn is_still_hit(&self, id: i32) -> bool {
        self.player_with_id(id).is_some_and(|place| {
            let target = &self.players[place];
            target.move_type() == MoveType::BeingHit && target.state_number() != KNOCKED_OUT_STATE
        })
    }
}

/// One tick less of a `HitOverride` with time left, which goes once it runs out. One with no
/// time, or of -1, stays as it is.
fn count_down_hit_override(hit_override: &mut HitOverrideSlot) {
    if hit_override.time > 0 {
        hit_override.time -= 1;
        if hit_override.time == 0 {
            *hit_override = HitOverrideSlot::default();
        }
    }
}

/// A corner push one tick on: `push` slowed by [`CORNER_PUSH_DECAY`], and stopped once slower
/// than `slowest`.
fn slowed_corner_push(push: f64, slowest: f64) -> f64 {
    let slowed = push * CORNER_PUSH_DECAY;
    if slowed.abs() < slowest {
        0.0
    } else {
        slowed
    }
}

/// Where `x` lands once held between `left` and `right`, the way a player is held on the screen:
/// first no further left than `left`, then no further right than `right`. A room narrower than
/// the player, where `left` is past `right`, leaves it at `right` rather than failing.
fn kept_in_room(x: f64, left: f64, right: f64) -> f64 {
    x.max(left).min(right)
}

#[cfg(test)]
mod tests {
    use super::{count_down_hit_override, kept_in_room, slowed_corner_push, HitOverrideSlot, CORNER_PUSH_DECAY};

    #[test]
    fn a_hit_override_counts_down_and_goes_once_its_time_runs_out() {
        let mut hit_override = HitOverrideSlot {
            state: 900,
            time: 2,
            ..HitOverrideSlot::default()
        };
        count_down_hit_override(&mut hit_override);
        assert_eq!((hit_override.time, hit_override.state), (1, 900));
        count_down_hit_override(&mut hit_override);
        assert_eq!(hit_override, HitOverrideSlot::default(), "gone");
        assert!(!hit_override.is_on());
        let mut lasting = HitOverrideSlot {
            time: -1,
            ..HitOverrideSlot::default()
        };
        count_down_hit_override(&mut lasting);
        assert_eq!(lasting.time, -1, "until replaced");
    }

    #[test]
    fn a_corner_push_slows_each_tick_and_stops_below_the_slowest() {
        assert_eq!(slowed_corner_push(-10.0, 1.0), -10.0 * CORNER_PUSH_DECAY);
        assert_eq!(slowed_corner_push(1.5, 1.0), 1.5 * CORNER_PUSH_DECAY);
        assert_eq!(slowed_corner_push(1.4, 1.0), 0.0, "0.98 is below one unit");
        assert_eq!(slowed_corner_push(-1.4, 1.0), 0.0);
        assert_eq!(
            slowed_corner_push(2.0, 2.0),
            0.0,
            "in a game twice as wide, the slowest is two units"
        );
    }

    #[test]
    fn a_place_inside_the_room_stays() {
        assert_eq!(kept_in_room(5.0, -10.0, 10.0), 5.0);
    }

    #[test]
    fn a_place_outside_the_room_is_brought_to_its_edge() {
        assert_eq!(kept_in_room(-20.0, -10.0, 10.0), -10.0);
        assert_eq!(kept_in_room(20.0, -10.0, 10.0), 10.0);
    }

    #[test]
    fn a_room_narrower_than_the_player_ends_at_its_right_edge() {
        assert_eq!(kept_in_room(0.0, 30.0, -30.0), -30.0);
        assert_eq!(kept_in_room(50.0, 30.0, -30.0), -30.0);
        assert_eq!(kept_in_room(-50.0, 30.0, -30.0), -30.0);
    }
}
