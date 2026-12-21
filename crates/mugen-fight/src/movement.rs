//! What the engine moves a player by itself, from the buttons, before state code runs, and the
//! guard flag it works out once that code has run.

use mugen_expressions::{cell, MoveType, StateType};
use mugen_input::{ButtonSet, PlayerButton};
use mugen_states::{AffectedTeam, Assertion};

use crate::fight_tick::{FightTick, FightWorld};
use crate::{is_common_guard_state, Player, PlayerSlots, MOST_ROOT_PLAYERS};

const STANDING_STATE: i32 = 0;
const STAND_TO_CROUCH_STATE: i32 = 10;
const CROUCHING_STATE: i32 = 11;
const CROUCH_TO_STAND_STATE: i32 = 12;
const WALKING_STATE: i32 = 20;
const JUMP_START_STATE: i32 = 40;
const AIR_JUMP_START_STATE: i32 = 45;
const LANDING_STATE: i32 = 52;
const RUNNING_STATE: i32 = 100;
/// Where guarding starts.
const GUARD_START_STATE: i32 = 120;
/// What a new press can take off the time left lying down: from 1 to half of it, rounded up.
/// Follows Ikemen-GO.
const MASHING_DIVISOR: i32 = 2;
/// The action a player turning shows, standing and crouching.
const TURNING_ACTION: i32 = 5;
const CROUCH_TURNING_ACTION: i32 = 6;
/// The `RoundState` past which a player has no way to act.
const ROUND_OVER_STATE: i32 = 3;

/// What the buttons ask a player to do.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Request {
    Nothing,
    Walk,
    Crouch,
    Jump,
    AirJump,
    Guard,
}

impl FightWorld<'_> {
    /// What it means to turn by itself, in the states that can. Follows Ikemen-GO: a root player
    /// with control, or any once the round is over, turns to face its opponent when that one is
    /// behind it, not at its very place, unless it asserts `NoAutoTurn` or the stage's `autoturn`
    /// is 0. With no opponent now, it faces the last it had. Standing or crouching, it shows
    /// turning.
    fn turn_towards_opponent(&mut self, slot: usize) {
        let player = &self.players[slot];
        let round_over = player.cells[cell::ROUND_STATE] >= ROUND_OVER_STATE;
        let may_turn = player.helper.is_none() && (player.has_control() || round_over);
        if !may_turn || player.assertions.contains(Assertion::NoAutoTurn) || !self.data.stage.auto_turn {
            return;
        }
        let Some(faced) = player.faced_opponent(self.players) else {
            return;
        };
        let mut ahead = (self.players[faced].position.x - player.position.x) * player.facing.sign() as f64;
        if self.character_of(slot).plays_by_older_rules() {
            // Follows Ikemen-GO: a character older than 1.0 reads it in whole units of its own.
            ahead = (ahead / self.running_scale(slot)).trunc();
        }
        if ahead >= 0.0 {
            return;
        }
        match player.state_type() {
            StateType::Standing => self.show_turning(slot, TURNING_ACTION),
            StateType::Crouching => self.show_turning(slot, CROUCH_TURNING_ACTION),
            StateType::Air | StateType::LyingDown => {}
        }
        let turned = self.players[slot].facing.turned();
        self.players[slot].set_facing(turned);
    }

    /// Plays the turning action unless it is already playing it, so turning twice in one
    /// doesn't start it over.
    fn show_turning(&mut self, slot: usize, number: i32) {
        if self.players[slot].animation_number() != number {
            self.change_animation(slot, number, 0);
        }
    }

    /// `ChangeState` turns too, if the stage has players turn at all.
    pub(crate) fn turn_on_change_of_state(&mut self, slot: usize) {
        let player = &self.players[slot];
        let on_the_ground = matches!(player.state_type(), StateType::Standing | StateType::Crouching);
        let round_goes_on = player.cells[cell::ROUND_STATE] < ROUND_OVER_STATE;
        // The engine turns a side's own player, never a helper.
        let is_helper = player.helper.is_some();
        if !is_helper && player.has_control() && on_the_ground && round_goes_on && self.data.stage.auto_turn {
            self.turn_towards_opponent(slot);
        }
    }
}

impl FightWorld<'_> {
    /// Works out the guard flag of `slot` again, once its state code has run this tick: whether
    /// a hit checked now would be guarded. Follows Ikemen-GO: it goes by back as the buttons were
    /// read this tick, and by the control, state, move type and state type the state code left
    /// (see [`can_guard`]). The fight's tick calls it right after the player's states have run, and
    /// for a player a pause stops once its buttons are read, so it guards by what it holds then.
    ///
    /// Out of a guard state it also has to have been ready as the tick began, as authors found:
    /// <https://w.atwiki.jp/mugencns/pages/42.html>. So one whose stun ends, or whose attack does,
    /// guards from the next tick on. Ikemen-GO lets it guard a tick sooner, and makes up for that
    /// with a tick more of stun.
    ///
    /// The rest is Ikemen-GO's, and that page differs: one ready as the tick began guards even if it
    /// starts an attack on it, which the page gives as hearsay; a guard state guards without back,
    /// and not at all during a `Pause` or a `SuperPause`; and guarding by hand needs an enemy that
    /// attacks, or a projectile, as the tick begins.
    pub(crate) fn update_guard_flag(&mut self, slot: usize) {
        let was_ready = self.ready_to_guard[slot];
        let player = &mut self.players[slot];
        let ready = was_ready || is_common_guard_state(player.state_number());
        player.guarding = ready && can_guard(player, player.holds_back);
    }
}

impl PlayerSlots {
    /// The other side's players and helpers, in slot order.
    fn enemies_of(&self, slot: usize) -> impl Iterator<Item = usize> + '_ {
        let side = self[slot].side;
        (0..self.reach()).filter(move |other| {
            let player = &self[*other];
            player.in_use && player.side != side
        })
    }

    /// Whether an enemy, a helper too, or one of their projectiles, is close enough for `slot`
    /// to start guarding, from where everyone is now.
    fn an_enemy_is_close_enough_to_guard(&self, slot: usize) -> bool {
        let x = self[slot].position.x;
        self.enemies_of(slot).any(|enemy| {
            guard_distance_reaches(&self[enemy], x) || self.a_projectile_is_close_enough_to_guard(enemy, slot)
        })
    }

    /// Works out every player's [`in_guard_distance`](Player::in_guard_distance): whether an
    /// enemy attacks close enough in front of it to guard, or one of their projectiles is. The
    /// hit check calls it as it starts. Follows Ikemen-GO: the flag is found once a tick, at the
    /// hit check, and walking back, starting to guard and `InGuardDist` read it on the next
    /// tick, so every player sees the others as they were then, whatever order players run in.
    /// Our own rule: it is found for every player at once, before any hit of the check lands.
    pub(crate) fn find_who_is_in_guard_distance(&mut self) {
        for slot in 0..self.reach() {
            let close_enough = self[slot].in_use && self.an_enemy_is_close_enough_to_guard(slot);
            self[slot].in_guard_distance = close_enough;
        }
    }
}

/// Whether `attacker` has a player at `x` in front of it, nearer than its guard distance, while
/// it attacks. Follows Ikemen-GO: only the attack move type counts, its attack has to reach the
/// other side, and the distance is along where it faces, from more than nothing, so a player at
/// its very place isn't in it, to less than its guard distance.
fn guard_distance_reaches(attacker: &Player, x: f64) -> bool {
    let ahead = (x - attacker.position.x) * attacker.facing.sign() as f64;
    let reaches_enemies = attacker
        .attack
        .definition
        .is_none_or(|definition| definition.affected_team != AffectedTeam::Friend);
    attacker.move_type() == MoveType::Attack && reaches_enemies && ahead > 0.0 && ahead < attacker.attack.guard_distance
}

impl FightTick<'_> {
    /// Turns a player to face its opponent, in the states and at the time it can. It comes
    /// before the buttons are read.
    /// Follows Ikemen-GO: standing, crouching and walking, and in jump land once its animation
    /// has ended, but never while a pause holds the player; a stage with `autoturn = 0` turns
    /// no one (see [`FightWorld::turn_towards_opponent`]).
    pub(crate) fn auto_turn(&mut self, slot: usize) {
        let player = &self.world.players[slot];
        if !self.world.pauses.lets_run(&player.move_times) {
            return;
        }
        let animation = self.world.animation_of(slot);
        let can_turn = match player.state_number() {
            STANDING_STATE | CROUCHING_STATE | WALKING_STATE => true,
            LANDING_STATE => player.animation.animation_time(animation) == 0,
            _ => false,
        };
        if can_turn {
            self.world.turn_towards_opponent(slot);
        }
    }

    /// Reads the buttons, into commands and into what the engine moves a player by itself: it
    /// walks, crouches and jumps by what is held, without asking any command. A state changed
    /// here runs this same tick.
    pub(crate) fn read_input(&mut self, slot: usize) {
        // A helper with `keyctrl` reads its root's buttons.
        let input = self.world.input.players[self.world.players.root_slot_of(slot)];
        let facing_left = self.world.players[slot].facing.is_left();
        let relative = input.held.relative_to_facing(facing_left);
        let first_command = cell::FIRST_COMMAND;
        let names = self.update_commands(slot, relative);

        let player = &self.world.players[slot];
        // On the screen forward is `Right` and back is `Left`, once relative to facing.
        let forward = relative.contains(PlayerButton::Right);
        let back = relative.contains(PlayerButton::Left);
        let down = relative.contains(PlayerButton::Down);
        let state_type = player.state_type();
        // Back walks unless the last hit check found an enemy close enough to guard against.
        let back_walks = !player.in_guard_distance || player.assertions.contains(Assertion::NoStandGuard);
        let mut request = requested(state_type, relative, input.pressed, back_walks);
        let keeps_crouching = state_type == StateType::Crouching && down;
        if requests_guard(player, back) {
            request = Request::Guard;
        }
        let mut keeps_crouching = keeps_crouching;
        let mut walk_released = forward == back;
        let input_stopped = player.input_stopped;
        // What the guard flag goes by once the state code has run. A stopped player holds nothing.
        self.world.players[slot].holds_back = back && !input_stopped;
        if input_stopped {
            // The round's end has stopped it: no command is active, and nothing starts. What it
            // holds counts as nothing.
            let player = &mut self.world.players[slot];
            player.cells[first_command..first_command + names].fill(0);
            player.commands.forget_what_is_true();
            request = Request::Nothing;
            keeps_crouching = false;
            walk_released = true;
        }
        let held = Held {
            keeps_crouching,
            walk_released,
        };
        self.act_on_buttons(slot, request, held, !input.pressed.is_empty());
        // However it left the ground, a player leaves with all its air jumps: its own
        // character's, whoever's states it runs.
        let own = self.world.data.characters.get(self.world.players[slot].character);
        let player = &mut self.world.players[slot];
        if player.state_type() != StateType::Air {
            player.air_jumps = own.constants.air_jump_count;
        }
    }

    /// Steps the commands of `slot` with what it holds, `relative` to the way it faces, and gives
    /// how many names the command list it reads has, one cell each.
    ///
    /// Follows Ikemen-GO: a player steps its own progress through the command list of every root
    /// player's character on every tick, and state code reads the list of whoever owns the
    /// states it runs. So a player that starts running another's states, as a throw's custom
    /// states, finds in that list everything it pressed before: what it began there goes on, and
    /// what it did there is still true. While a hit pause holds the player, what is true stays
    /// true, and what is pressed still counts; for a character older than 1.0 that lasts one tick
    /// past the hit pause. Near the end of a `Pause` or `SuperPause`, a player that can't move
    /// keeps what is true as the pause says.
    fn update_commands(&mut self, slot: usize, relative: ButtonSet) -> usize {
        let data = self.world.data;
        let tick = self.world.tick;
        let pauses = *self.world.pauses;
        let roots = self.world.players.roots();
        let mut root_characters = [0; MOST_ROOT_PLAYERS];
        for (character, root) in root_characters.iter_mut().zip(roots) {
            *character = root.character;
        }
        let root_characters = &root_characters[..roots.len()];
        let frozen = self.world.frozen[slot];
        let player = &mut self.world.players[slot];
        let commands_held = frozen || player.commands_held_over;
        player.commands_held_over = frozen && data.characters[player.state_owner].plays_by_older_rules();
        let least_time = (!commands_held).then(|| pauses.least_command_time(&player.move_times));
        let lists = root_characters
            .iter()
            .map(|character| (*character, &data.characters[*character].commands));
        player.commands.update(lists, relative, tick, least_time);
        self.show_commands(slot)
    }

    /// Writes into the command cells of `slot` what its commands say of the list of whoever owns
    /// the states it runs, from what they were stepped with on this tick, and gives how many
    /// names that list has. Past them are its owner's persistence cells, which stay.
    ///
    /// Follows Ikemen-GO, which looks the list up as each trigger is read: a change of owner
    /// during the tick, as `SelfState` or a hit's `p2stateno` makes, shows at once to the
    /// controllers that run after it ([`show_commands_of_state_owner`]). What it shows of
    /// `recovery` is the player's own list's ([`PlayerCommands::show`]).
    ///
    /// [`show_commands_of_state_owner`]: Self::show_commands_of_state_owner
    /// [`PlayerCommands::show`]: mugen_commands::PlayerCommands::show
    pub(crate) fn show_commands(&mut self, slot: usize) -> usize {
        let data = self.world.data;
        let player = &mut self.world.players[slot];
        let read = player.state_owner;
        let names = data.characters[read].commands.names().len();
        let cells = &mut player.cells[cell::FIRST_COMMAND..];
        player.commands.show(read, player.character, names, cells);
        names
    }

    /// Shows the commands of `slot` by the list of whoever owns the states it runs, when they
    /// show another's: its owner changed since they were last shown. Commands aren't stepped
    /// again.
    #[inline]
    pub(crate) fn show_commands_of_state_owner(&mut self, slot: usize) {
        let player = &self.world.players[slot];
        if !player.commands.shows(player.state_owner) {
            self.show_commands(slot);
        }
    }

    /// Shows the commands of `slot` by its own list, for the negative states of its own that
    /// it runs, whose `Command` triggers were written with that list, when they show another's:
    /// it runs another's states. The cells past that other's names, which its own may cover,
    /// are the given state's persistence: they are given back as its states show that list
    /// again ([`PlayerCommands::show_over`]). Follows Ikemen-GO, which reads a command by the
    /// list of the character whose state code runs.
    ///
    /// [`PlayerCommands::show_over`]: mugen_commands::PlayerCommands::show_over
    #[inline]
    pub(crate) fn show_own_commands(&mut self, slot: usize) {
        let data = self.world.data;
        let player = &mut self.world.players[slot];
        let own = player.character;
        if player.commands.shows(own) {
            return;
        }
        let names = data.characters[own].commands.names().len();
        let cells = &mut player.cells[cell::FIRST_COMMAND..];
        if player.state_owner == own {
            player.commands.show(own, own, names, cells);
        } else {
            player.commands.show_over(own, own, names, cells);
        }
    }

    /// Carries out what the buttons asked of `slot`: `request`, what is `held`, and mashing when a
    /// button was newly `pressed`.
    /// Follows Ikemen-GO: nothing of it for a player a `Pause` or `SuperPause` freezes.
    fn act_on_buttons(&mut self, slot: usize, request: Request, held: Held, pressed: bool) {
        if !self.world.pauses.lets_run(&self.world.players[slot].move_times) {
            return;
        }
        if pressed {
            self.mash(slot);
        }
        self.act_on(slot, request, held);
    }

    /// What a new press does while lying down, or falling again after a fall: it takes from 1
    /// to half of the time left lying down off it, at random. Follows Ikemen-GO.
    fn mash(&mut self, slot: usize) {
        let player = &self.world.players[slot];
        let get_hit = &player.get_hit;
        let lying = player.state_type() == StateType::LyingDown;
        if get_hit.recover_time <= 0 || !(get_hit.fall_count > 0 || lying) {
            return;
        }
        let most = (get_hit.recover_time + 1) / MASHING_DIVISOR;
        let cut = self.world.random.new_int(1, most);
        self.world.players[slot].get_hit.recover_time -= cut;
    }

    fn act_on(&mut self, slot: usize, request: Request, held: Held) {
        let world = &mut self.world;
        let player = &world.players[slot];
        let control = player.has_control();
        let number = player.state_number();
        match request {
            Request::Walk => {
                if control && !player.assertions.contains(Assertion::NoWalk) && number != WALKING_STATE {
                    world.change_state(slot, WALKING_STATE);
                }
            }
            Request::Jump => {
                // Holding up doesn't start a jump again while it is starting.
                if control && number != JUMP_START_STATE && player.cells[cell::ROUND_STATE] != ROUND_OVER_STATE {
                    world.change_state(slot, JUMP_START_STATE);
                }
            }
            Request::AirJump => {
                // Follows Ikemen-GO: reaching the height counts, and it doesn't start again on the
                // tick it started.
                let height = world.character_of(slot).constants.air_jump_height as f64 * world.scale_of(slot);
                let high_enough = player.position.y <= -height;
                let just_started = number == AIR_JUMP_START_STATE && player.time() == 0;
                if control && player.air_jumps > 0 && high_enough && !just_started {
                    world.players[slot].air_jumps -= 1;
                    world.change_state(slot, AIR_JUMP_START_STATE);
                }
            }
            Request::Crouch => {
                // Follows Ikemen-GO: with control, down held standing starts crouching, unless it
                // is starting already; it stops where it is, but from running, which slides on.
                if control && number != STAND_TO_CROUCH_STATE {
                    if number != RUNNING_STATE {
                        world.players[slot].velocity.x = 0.0;
                    }
                    world.change_state(slot, STAND_TO_CROUCH_STATE);
                }
            }
            Request::Guard => {
                // Follows Ikemen-GO: its velocity stays as it is, and it doesn't start again in a
                // guard state.
                if control && !is_common_guard_state(number) {
                    world.change_state(slot, GUARD_START_STATE);
                }
            }
            Request::Nothing => {
                // Follows Ikemen-GO: with control, a crouching player that lets go of down stands
                // up, unless it is standing up already.
                let stands_up = control
                    && player.state_type() == StateType::Crouching
                    && !held.keeps_crouching
                    && number != CROUCH_TO_STAND_STATE;
                if stands_up {
                    world.change_state(slot, CROUCH_TO_STAND_STATE);
                }
            }
        }
        // Follows Ikemen-GO: a walk ends, with control or without, once forward and back are held
        // alike, whatever up and down say.
        if held.walk_released && world.players[slot].state_number() == WALKING_STATE {
            world.change_state(slot, STANDING_STATE);
        }
    }
}

/// Whether `player`, holding `back` or not, would guard a hit: the rule of the guard flag.
/// Follows Ikemen-GO: back is held, and the player is idle with control or landing, or in a guard
/// state with or without control; its state type isn't one `NoStandGuard`, `NoCrouchGuard` or
/// `NoAirGuard` forbids, and it isn't lying down. Up held changes nothing, and no enemy needs to
/// be attacking. [`FightWorld::update_guard_flag`] says where authors found otherwise.
fn can_guard(player: &Player, back: bool) -> bool {
    let allowed = match player.state_type() {
        StateType::Standing => !player.assertions.contains(Assertion::NoStandGuard),
        StateType::Crouching => !player.assertions.contains(Assertion::NoCrouchGuard),
        StateType::Air => !player.assertions.contains(Assertion::NoAirGuard),
        StateType::LyingDown => false,
    };
    back && (ready_to_guard(player) || is_common_guard_state(player.state_number())) && allowed
}

/// Whether `player` could guard out of a guard state: idle with control or landing, and not lying
/// down.
pub(crate) fn ready_to_guard(player: &Player) -> bool {
    (player.has_control() || player.state_number() == LANDING_STATE)
        && player.move_type() == MoveType::Idle
        && player.state_type() != StateType::LyingDown
}

/// Whether the buttons, `back` held or not, ask `player` to start guarding, before its state code
/// runs. Follows Ikemen-GO: holding back would guard as the player is now, the last hit check found
/// an enemy close enough, and it isn't guarding already. Holding forward too changes nothing.
/// Ikemen-GO asks again once the states have run; here it waits for the next tick, as the guard
/// does ([`FightWorld::update_guard_flag`]).
fn requests_guard(player: &Player, back: bool) -> bool {
    can_guard(player, back) && player.in_guard_distance && !is_common_guard_state(player.state_number())
}

/// What the held directions say beyond a request.
#[derive(Clone, Copy)]
struct Held {
    /// Down is held by a crouching player.
    keeps_crouching: bool,
    /// Forward and back are both held or both let go.
    walk_released: bool,
}

/// What the held directions, relative to facing, and the newly pressed buttons ask of a player
/// of `state_type`. Follows Ikemen-GO: standing, up held jumps, else down held crouches, else it
/// walks when forward is held or back is, not both, back counting only when `back_walks`; in the
/// air, up newly pressed jumps again.
fn requested(state_type: StateType, held: ButtonSet, pressed: ButtonSet, back_walks: bool) -> Request {
    match state_type {
        StateType::Standing => {
            let forward = held.contains(PlayerButton::Right);
            let back = held.contains(PlayerButton::Left) && back_walks;
            if held.contains(PlayerButton::Up) {
                Request::Jump
            } else if held.contains(PlayerButton::Down) {
                Request::Crouch
            } else if forward != back {
                Request::Walk
            } else {
                Request::Nothing
            }
        }
        StateType::Air if pressed.contains(PlayerButton::Up) => Request::AirJump,
        _ => Request::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use mugen_commands::CommandRoom;

    use super::*;
    use crate::Facing;

    fn attacking_at(x: f64, facing: Facing, guard_distance: f64) -> Player {
        let mut attacker = Player::with_life(1000);
        attacker.position.x = x;
        attacker.set_facing(facing);
        attacker.attack.guard_distance = guard_distance;
        attacker.cells[cell::MOVE_TYPE] = cell::move_type_number(MoveType::Attack);
        attacker
    }

    #[test]
    fn the_guard_distance_reaches_ahead_from_past_the_attacker_to_short_of_its_end() {
        let attacker = attacking_at(10.0, Facing::Right, 100.0);
        assert!(guard_distance_reaches(&attacker, 60.0));
        assert!(guard_distance_reaches(&attacker, 10.5));
        assert!(!guard_distance_reaches(&attacker, 10.0), "not at its very place");
        assert!(!guard_distance_reaches(&attacker, 110.0), "not at its end");
        assert!(!guard_distance_reaches(&attacker, 0.0), "not behind it");
        let turned = attacking_at(10.0, Facing::Left, 100.0);
        assert!(guard_distance_reaches(&turned, -40.0));
        assert!(!guard_distance_reaches(&turned, 60.0));
    }

    #[test]
    fn only_an_attacking_player_has_a_guard_distance() {
        let mut idle = attacking_at(0.0, Facing::Right, 100.0);
        idle.cells[cell::MOVE_TYPE] = cell::move_type_number(MoveType::Idle);
        assert!(!guard_distance_reaches(&idle, 50.0));
    }

    fn idle_with_control(state_type: StateType) -> Player {
        let mut player = Player::with_life(1000);
        player.cells[cell::CONTROL] = 1;
        player.cells[cell::STATE_TYPE] = cell::state_type_number(state_type);
        player.cells[cell::MOVE_TYPE] = cell::move_type_number(MoveType::Idle);
        player
    }

    #[test]
    fn the_guard_flag_goes_by_the_state_the_state_code_left() {
        let mut player = idle_with_control(StateType::Standing);
        assert!(can_guard(&player, true));
        assert!(!can_guard(&player, false), "back has to be held");
        // Its state code started an attack this tick: it doesn't guard while it attacks.
        player.cells[cell::MOVE_TYPE] = cell::move_type_number(MoveType::Attack);
        assert!(!can_guard(&player, true));
        // Without control it guards only landing or in a guard state.
        let mut player = idle_with_control(StateType::Standing);
        player.cells[cell::CONTROL] = 0;
        assert!(!can_guard(&player, true));
        player.cells[cell::STATE_NUMBER] = LANDING_STATE;
        assert!(can_guard(&player, true));
        player.cells[cell::STATE_NUMBER] = GUARD_START_STATE;
        player.cells[cell::MOVE_TYPE] = cell::move_type_number(MoveType::BeingHit);
        assert!(can_guard(&player, true), "in a guard state, whatever its move type");
    }

    #[test]
    fn each_state_type_guards_unless_its_assertion_forbids_it_and_lying_down_never_does() {
        let mut standing = idle_with_control(StateType::Standing);
        standing.assertions.insert(Assertion::NoCrouchGuard);
        assert!(can_guard(&standing, true));
        standing.assertions.insert(Assertion::NoStandGuard);
        assert!(!can_guard(&standing, true));
        let mut crouching = idle_with_control(StateType::Crouching);
        crouching.assertions.insert(Assertion::NoStandGuard);
        assert!(can_guard(&crouching, true));
        crouching.assertions.insert(Assertion::NoCrouchGuard);
        assert!(!can_guard(&crouching, true));
        let mut in_the_air = idle_with_control(StateType::Air);
        assert!(can_guard(&in_the_air, true));
        in_the_air.assertions.insert(Assertion::NoAirGuard);
        assert!(!can_guard(&in_the_air, true));
        assert!(!can_guard(&idle_with_control(StateType::LyingDown), true));
    }

    #[test]
    fn a_guard_starts_only_in_guard_distance_and_not_again_while_guarding() {
        let mut player = idle_with_control(StateType::Standing);
        assert!(!requests_guard(&player, true), "no enemy close enough");
        player.in_guard_distance = true;
        assert!(requests_guard(&player, true));
        assert!(!requests_guard(&player, false));
        player.cells[cell::STATE_NUMBER] = GUARD_START_STATE;
        assert!(!requests_guard(&player, true));
    }

    #[test]
    fn who_is_in_guard_distance_is_found_at_the_hit_check_and_read_until_the_next() {
        let mut defender = Player::with_life(1000);
        defender.position.x = 50.0;
        let mut attacker = attacking_at(0.0, Facing::Right, 100.0);
        attacker.side = 1;
        // What an earlier check found goes.
        attacker.in_guard_distance = true;
        let mut players = PlayerSlots::new([defender, attacker], 0, 0, CommandRoom::default());
        players.find_who_is_in_guard_distance();
        assert!(players[0].in_guard_distance);
        assert!(!players[1].in_guard_distance, "an idle enemy puts no one in it");
        // The attacker moves on during the next tick: what the defender reads stays as found.
        players[1].position.x = 500.0;
        assert!(players[0].in_guard_distance);
        players.find_who_is_in_guard_distance();
        assert!(!players[0].in_guard_distance);
    }

    #[test]
    fn players_attacking_each_other_are_found_alike_whatever_their_slots() {
        let first = attacking_at(0.0, Facing::Right, 100.0);
        let mut second = attacking_at(60.0, Facing::Left, 100.0);
        second.side = 1;
        let mut players = PlayerSlots::new([first, second], 0, 0, CommandRoom::default());
        players.find_who_is_in_guard_distance();
        assert!(players[0].in_guard_distance && players[1].in_guard_distance);
        // A partner's attack puts no one in guard distance.
        players[1].side = 0;
        players.find_who_is_in_guard_distance();
        assert!(!players[0].in_guard_distance && !players[1].in_guard_distance);
    }
}
