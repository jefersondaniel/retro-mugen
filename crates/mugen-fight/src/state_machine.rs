//! Running a player's states: which ones, in what order, and what entering one does.

use mugen_characters::CharacterData;
use mugen_expressions::{cell, ExpressionId, ProgramCursor};
use mugen_states::{CharacterStates, Persistence, Physics, StateDefinition, NEGATIVE_STATE_NUMBERS};

use crate::fight_tick::{FightTick, FightWorld, WorkingCode};
use crate::state_controllers::ControllerResult;
use crate::{Facing, Player};

/// How many times a tick a player can enter another state, past which it is stuck in a loop.
/// Follows Ikemen-GO: that player's tick stops short there.
const MOST_STATE_CHANGES_PER_TICK: u32 = 2500;
const STANDING_STATE: i32 = 0;
const LANDING_STATE: i32 = 52;
const CROUCHING_STATE: i32 = 11;
const JUMP_DOWN_STATE: i32 = 51;
const GUARD_END_STATE: i32 = 140;
/// The only negative state a player runs while in another's states.
const STATE_RUN_IN_ANOTHERS_STATES: i32 = -2;
/// The negative state of commands, which a helper runs only with `keyctrl`.
const KEYS_STATE: i32 = -1;
/// A state whose air physics doesn't land by itself.
const HOP_BACK_STATE: i32 = 105;
/// The statedef `anim` that keeps the animation playing.
const KEEP_ANIMATION: i32 = -1;
/// The statedef `anim` that Ikemen-GO turns into an empty animation, showing nothing. A player
/// here always plays one of its character's actions, so this is our own rule: it keeps the
/// animation playing, as [`KEEP_ANIMATION`] does.
const EMPTY_ANIMATION: i32 = -2;
/// The action a statedef `anim` below 0 plays, other than [`KEEP_ANIMATION`] and
/// [`EMPTY_ANIMATION`]. Follows Ikemen-GO.
const NEGATIVE_ANIMATION_ACTION: i32 = 0;
/// How many ticks of its clock a controller that fires on every tick waits after it fires.
const NEXT_TICK: i32 = 1;
/// How long a controller that fires once in a state waits: past any clock.
const NEVER_AGAIN: i32 = i32::MAX;

impl FightTick<'_> {
    /// The states a player runs on a tick, then what moves it. It ends when no state has
    /// anything left to change. A player `frozen` by a hit pause runs only the controllers that
    /// say to, enters no state and doesn't move.
    ///
    /// The negative states run first, those [`Player::runs_negative_state`] says. One that
    /// destroys itself stops there.
    pub(crate) fn run_states(&mut self, slot: usize, frozen: bool) {
        let character = self.world.character_of(slot);
        let states = &character.states;
        for (number, index) in NEGATIVE_STATE_NUMBERS.iter().zip(states.negative_states()) {
            // Asked at each, as a `SelfState` in -2 brings it back to its own states for -1.
            let Some(index) = index.filter(|_| self.world.players[slot].runs_negative_state(*number)) else {
                continue;
            };
            self.run_negative_state(slot, states, index);
            if !self.world.players[slot].in_use {
                return;
            }
        }
        let mut changes = 0;
        self.run_current_states(slot, &mut changes, frozen);
        if frozen || !self.world.players[slot].in_use {
            return;
        }
        if changes <= MOST_STATE_CHANGES_PER_TICK && self.get_up(slot) {
            changes += 1;
            self.run_current_states(slot, &mut changes, frozen);
        }
        while changes <= MOST_STATE_CHANGES_PER_TICK && self.leave_guard_end(slot) {
            changes += 1;
            self.run_current_states(slot, &mut changes, frozen);
        }
        // A landing runs the new state's code, and doesn't move the player again.
        if changes <= MOST_STATE_CHANGES_PER_TICK && self.move_player(slot, character) {
            self.run_current_states(slot, &mut changes, frozen);
        }
    }

    /// A negative state. A change of state stops its list, and the states after it still run.
    /// Follows Ikemen-GO: `persistent` counts only in states numbered 0 and up, so a controller
    /// here can fire on every tick, whatever it writes.
    fn run_negative_state(&mut self, slot: usize, states: &CharacterStates, index: u32) {
        self.show_own_commands(slot);
        let character = self.world.players[slot].character;
        let working = self.working_code_of(slot, character);
        let mut cursor = states.state(index).program.start();
        self.walk_controllers(slot, states, &mut cursor, HonoursPersistence::No);
        self.world.working_code = working;
    }

    /// Says that `slot` runs the code of `character` from now on, and gives whose code ran
    /// before, for the caller to put back once it is done.
    fn working_code_of(&mut self, slot: usize, character: usize) -> Option<WorkingCode> {
        self.world.working_code.replace(WorkingCode {
            player: slot,
            character,
        })
    }

    /// The state the player is in. True when it changed to another, which then runs too. What
    /// entering a state does waits for a tick that isn't frozen, as `Time` stays at 0 till then.
    fn run_current_state(&mut self, slot: usize, frozen: bool) -> bool {
        if !self.world.players[slot].in_use {
            return false;
        }
        // A change of owner earlier in the tick shows to its controllers.
        self.show_commands_of_state_owner(slot);
        let player = &self.world.players[slot];
        let owner = self.world.data.characters.get(player.state_owner);
        // Follows Ikemen-GO: a state the player's states don't have is an empty one, which changes
        // nothing on entering it, not even what other states clear, and runs nothing.
        let Some(index) = player.state_index else {
            return false;
        };
        let states = &owner.states;
        let definition = states.state(index);
        let working = self.working_code_of(slot, player.state_owner);
        if self.world.players[slot].time() == 0 && !frozen {
            self.enter_state(slot, states, definition);
        }
        let mut cursor = definition.program.start();
        let changed = self.walk_controllers(slot, states, &mut cursor, HonoursPersistence::Yes);
        self.world.working_code = working;
        changed
    }

    /// Runs the controllers whose triggers pass. True when one changed state, which ends it.
    /// With [`HonoursPersistence::Yes`], one that fires is then held as its `persistent` says.
    fn walk_controllers(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        cursor: &mut ProgramCursor,
        persistence: HonoursPersistence,
    ) -> bool {
        while let Some(number) = self.machine.next_firing(&states.program, cursor, slot, &mut self.world) {
            let controller = states.controller(number);
            let held_until_cell = controller
                .held_until_cell
                .filter(|_| persistence == HonoursPersistence::Yes);
            if let Some(cell) = held_until_cell {
                // Follows Ikemen-GO: held for as many ticks as `persistent` says, counted only
                // out of hit pause unless it ignores hit pauses. Entering a state lets it go.
                let clock = if controller.ignores_hit_pause {
                    cell::STATE_TICKS
                } else {
                    cell::TIME
                };
                let cells = &mut self.world.players[slot].cells;
                let held_until = cells[clock].saturating_add(wait_of(controller.persistence));
                cells[usize::from(cell)] = cell::persistence_cell_value(held_until);
            }
            if self.run_controller(slot, states, controller) == ControllerResult::ChangedState {
                return true;
            }
        }
        false
    }

    /// What is written into a state's `[Statedef]`, applied once on entering it. Follows
    /// Ikemen-GO's order: what its controllers wait for goes, then `type`, `movetype` and
    /// `physics`, then `hitcountpersist`, `movehitpersist` and `hitdefpersist`, each worked out
    /// once those before have cleared what they clear, then `sprpriority`, `facep2`, `juggle`,
    /// `velset`, `anim`, `ctrl` and `poweradd`.
    fn enter_state(&mut self, slot: usize, states: &CharacterStates, definition: &StateDefinition) {
        let first_wait = states.first_persistence_cell();
        let waits = first_wait..first_wait + usize::from(definition.persistence_cell_count);
        self.world.players[slot].cells[waits].fill(0);
        if let Some(state_type) = definition.state_type {
            self.world.set_state_type_cell(slot, state_type);
        }
        if let Some(move_type) = definition.move_type {
            self.world.players[slot].cells[cell::MOVE_TYPE] = cell::move_type_number(move_type);
        }
        if let Some(physics) = definition.physics {
            self.world.players[slot].physics = physics;
        }
        if !self.persists(slot, states, definition.hit_count_persist) {
            self.clear_hit_counts(slot);
        }
        if !self.persists(slot, states, definition.move_hit_persist) {
            self.clear_move_contact(slot);
        }
        if !self.persists(slot, states, definition.hit_definition_persist) {
            self.clear_attack(slot);
        }
        if let Some(priority) = definition.sprite_priority {
            let value = self.evaluate_int(slot, states, priority);
            self.world.players[slot].sprite_priority = value;
        }
        if let Some(face) = definition.face_opponent {
            if self.evaluate_int(slot, states, face) != 0 {
                self.world.face_opponent(slot);
            }
        }
        if let Some(juggle) = definition.juggle {
            let value = self.evaluate_int(slot, states, juggle);
            self.world.players[slot].attack.juggle = value;
        }
        self.statedef_velocity(slot, states, definition);
        self.statedef_animation(slot, states, definition);
        self.statedef_control(slot, states, definition);
        if let Some(power) = definition.power_add {
            let value = self.evaluate_int(slot, states, power);
            self.world.add_power(slot, value);
        }
    }

    /// Whether a statedef's `hitcountpersist`, `movehitpersist` or `hitdefpersist` keeps what it
    /// names: written and not 0.
    fn persists(&mut self, slot: usize, states: &CharacterStates, flag: Option<ExpressionId>) -> bool {
        flag.is_some_and(|flag| self.evaluate_int(slot, states, flag) != 0)
    }

    /// A statedef's `velset`, on entering its state.
    fn statedef_velocity(&mut self, slot: usize, states: &CharacterStates, definition: &StateDefinition) {
        let scale = self.world.running_scale(slot);
        if let Some(x) = definition.velocity_x {
            // Follows Ikemen-GO: a written component is always set; only an omitted one keeps
            // its velocity.
            let value = self.evaluate_float(slot, states, x);
            let player = &mut self.world.players[slot];
            player.velocity.x = value * scale * player.facing.sign() as f64;
        }
        if let Some(y) = definition.velocity_y {
            let value = self.evaluate_float(slot, states, y);
            self.world.players[slot].velocity.y = value * scale;
        }
    }

    /// A statedef's `anim`, on entering its state.
    fn statedef_animation(&mut self, slot: usize, states: &CharacterStates, definition: &StateDefinition) {
        if let Some(animation) = definition.animation {
            // Besides the two that keep the animation, a number plays its action, and a negative
            // plays [`NEGATIVE_ANIMATION_ACTION`], following Ikemen-GO.
            let number = self.evaluate_int(slot, states, animation);
            if number != KEEP_ANIMATION && number != EMPTY_ANIMATION {
                self.world
                    .change_animation(slot, number.max(NEGATIVE_ANIMATION_ACTION), 0);
            }
        }
    }

    /// A statedef's `ctrl`, on entering its state.
    fn statedef_control(&mut self, slot: usize, states: &CharacterStates, definition: &StateDefinition) {
        if let Some(control) = definition.control {
            // Follows Ikemen-GO: any value is written, so a nonzero one, negatives included,
            // gives control.
            let value = self.evaluate_int(slot, states, control);
            self.world.players[slot].cells[cell::CONTROL] = (value != 0) as i32;
        }
    }

    /// `HitCount` and `UniqHitCount` back to 0, on entering a state without `hitcountpersist`.
    fn clear_hit_counts(&mut self, slot: usize) {
        let cells = &mut self.world.players[slot].cells;
        cells[cell::HIT_COUNT] = 0;
        cells[cell::UNIQUE_HIT_COUNT] = 0;
    }

    /// What `MoveHit` and the others read, on entering a state without `movehitpersist`.
    fn clear_move_contact(&mut self, slot: usize) {
        let cells = &mut self.world.players[slot].cells;
        cells[cell::MOVE_HIT] = 0;
        cells[cell::MOVE_CONTACT] = 0;
        cells[cell::MOVE_GUARDED] = 0;
        cells[cell::MOVE_REVERSED] = 0;
    }

    /// The attack goes, and with it what `HitDefAttr` reads, and guarding goes back to
    /// `attack.dist`: on entering a state without `hitdefpersist`.
    fn clear_attack(&mut self, slot: usize) {
        let scale = self.world.scale_of(slot);
        let distance = self.world.character_of(slot).constants.attack_distance as f64 * scale;
        let attack = &mut self.world.players[slot].attack;
        attack.active = false;
        if let Some(definition) = &mut attack.definition {
            definition.attributes = mugen_expressions::HitAttributes::NONE;
        }
        attack.guard_distance = distance;
    }

    pub(crate) fn evaluate_int(&mut self, slot: usize, states: &CharacterStates, id: ExpressionId) -> i32 {
        self.machine
            .evaluate(&states.program, id, slot, &mut self.world)
            .to_int()
    }

    /// A parameter that is a float, rounded to an `f32` whatever it ends up in.
    pub(crate) fn evaluate_float(&mut self, slot: usize, states: &CharacterStates, id: ExpressionId) -> f64 {
        self.machine
            .evaluate(&states.program, id, slot, &mut self.world)
            .to_float() as f64
    }

    /// Runs the current state, and the states it changes to.
    fn run_current_states(&mut self, slot: usize, changes: &mut u32, frozen: bool) {
        while self.run_current_state(slot, frozen) {
            *changes += 1;
            if *changes > MOST_STATE_CHANGES_PER_TICK {
                break;
            }
        }
    }

    /// Ends a guard's end once it is over. True when it changed state.
    fn leave_guard_end(&mut self, slot: usize) -> bool {
        let number = self.world.players[slot].state_number();
        if number != GUARD_END_STATE || !self.world.guard_end_is_over(slot) {
            return false;
        }
        let next = match self.world.players[slot].state_type() {
            mugen_expressions::StateType::Crouching => CROUCHING_STATE,
            mugen_expressions::StateType::Air => JUMP_DOWN_STATE,
            _ => STANDING_STATE,
        };
        self.world.change_state(slot, next);
        true
    }

    /// Moves a player by its velocity, but on the axes it is held on, and applies its physics. True
    /// when it landed. Follows Ikemen-GO: from the first tick its hold no longer puts it in place, it
    /// moves.
    fn move_player(&mut self, slot: usize, character: &CharacterData) -> bool {
        let player = &mut self.world.players[slot];
        let frozen = player.position_frozen;
        if !frozen && !player.hold.is_some_and(|hold| hold.keeps_still_x()) {
            player.position.x += player.velocity.x;
        }
        if !frozen && !player.hold.is_some_and(|hold| hold.keeps_still_y()) {
            player.position.y += player.velocity.y;
        }
        self.apply_physics(slot, character)
    }

    /// Applies a player's physics. True when it landed.
    fn apply_physics(&mut self, slot: usize, character: &CharacterData) -> bool {
        let game_width = self.world.data.game_width;
        let scale = self.world.scale_of(slot);
        let player = &mut self.world.players[slot];
        let constants = &character.constants;
        match player.physics {
            // Follows Ikemen-GO: friction slows the player, then one slower than `SLOWEST_SLIDE`
            // stops. `stand.friction.threshold` has no part here: the stock `common1.cns` is what
            // checks it, in its states 0, 52 and 106, so that older characters keep working:
            // https://web.archive.org/web/20150101030029/http://elecbyte.com/forum/index.php?action=printpage;topic=265.0
            Physics::Standing => {
                let velocity = constants.stand_friction as f64 * player.velocity.x;
                let slowest = SLOWEST_SLIDE * game_width as f64 / SLOWEST_SLIDE_SCREEN_WIDTH;
                player.velocity.x = if velocity.abs() < slowest { 0.0 } else { velocity };
                false
            }
            // Follows Ikemen-GO: friction alone, with no speed under which the player stops.
            Physics::Crouching => {
                player.velocity.x *= constants.crouch_friction as f64;
                false
            }
            Physics::Air => {
                let velocity = scale * constants.y_acceleration as f64 + player.velocity.y;
                player.velocity.y = velocity;
                if player.state_number() != HOP_BACK_STATE && velocity > 0.0 && player.position.y >= 0.0 {
                    self.world.change_state(slot, LANDING_STATE);
                    return true;
                }
                false
            }
            Physics::None => false,
        }
    }
}

impl Player {
    /// Whether it runs the negative state `number` on a tick, before the state it is in. A
    /// root player runs all three. A helper runs -1 only with `keyctrl`, and -3 and -2 only
    /// when it fights as a player does. In another player's states, it runs its own -2 alone
    /// of those.
    pub fn runs_negative_state(&self, number: i32) -> bool {
        let by_kind = match self.helper {
            None => true,
            Some(helper) if number == KEYS_STATE => helper.key_control,
            Some(helper) => helper.is_player_type(),
        };
        let in_own_states = self.state_owner == self.character;
        by_kind && (in_own_states || number == STATE_RUN_IN_ANOTHERS_STATES)
    }
}

/// The slowest a player slides under standing physics, in units a tick of a screen
/// [`SLOWEST_SLIDE_SCREEN_WIDTH`] wide: 1 for a character 320 wide, 4 for one 1280 wide.
const SLOWEST_SLIDE: f64 = 1.0;
const SLOWEST_SLIDE_SCREEN_WIDTH: f64 = 320.0;

/// Whether a walk through a state's controllers holds one that fired for as long as its
/// `persistent` says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum HonoursPersistence {
    /// A state numbered 0 and up.
    Yes,
    /// A negative state, where every controller can fire on every tick. Follows Ikemen-GO.
    No,
}

/// How many ticks of its clock a controller waits after it fires: `persistent` of them, and for
/// the rest of the state with `persistent = 0`. Follows Ikemen-GO.
fn wait_of(persistence: Persistence) -> i32 {
    match persistence {
        Persistence::EveryTick => NEXT_TICK,
        Persistence::OnceInState => NEVER_AGAIN,
        Persistence::Every(ticks) => ticks,
    }
}

impl FightWorld<'_> {
    /// Moves `slot` to the state `number`: only its number, its previous one and `Time`. All
    /// else happens when it first runs.
    pub(crate) fn change_state(&mut self, slot: usize, number: i32) {
        let owner = self.players[slot].state_owner;
        let index = self.data.characters[owner].states.index_of(number);
        let player = &mut self.players[slot];
        player.cells[cell::PREVIOUS_STATE_NUMBER] = player.cells[cell::STATE_NUMBER];
        player.cells[cell::STATE_NUMBER] = number;
        player.cells[cell::TIME] = 0;
        player.cells[cell::STATE_TICKS] = 0;
        player.state_index = index;
    }

    /// Plays the action `number`, from its element `element`, from the start when it has no
    /// such element. A character without that action goes on with what it plays. Even the
    /// same action starts again.
    pub(crate) fn change_animation(&mut self, slot: usize, number: i32, element: i32) {
        self.change_animation_of(slot, self.players[slot].character, number, element);
    }

    /// Plays the action `number` of the fight's character at `owner`, as `ChangeAnim2` plays the
    /// state owner's.
    pub(crate) fn change_animation_of(&mut self, slot: usize, owner: usize, number: i32, element: i32) {
        let character = self.data.characters.get(owner);
        let Some(index) = character.animations.index_of(number) else {
            return;
        };
        let animation = character.animations.at(index);
        let player = &mut self.players[slot];
        player.animation_owner = owner;
        player.boxes_from = character.collision.first_element(index);
        player.animation_index = index;
        player.animation = mugen_animations::AnimationState::at_element(animation, element);
        player.cells[cell::ANIMATION] = number;
        player.set_animation_time(animation);
    }

    /// The action `slot` plays, of whichever character's it is.
    pub(crate) fn animation_of(&self, slot: usize) -> &mugen_animations::Animation {
        let player = &self.players[slot];
        self.data.characters[player.animation_owner]
            .animations
            .at(player.animation_index)
    }

    /// Whether state 140's animation has played through.
    fn guard_end_is_over(&self, slot: usize) -> bool {
        let player = &self.players[slot];
        player.time() >= self.animation_of(slot).total_time_or_never()
    }

    /// `PowerAdd`, what a state adds on entering and what hits give. Once the round is decided,
    /// power stands still.
    /// Power is the side's: it is its leader's, what a partner or a helper gains goes to the
    /// leader, and every player of the side reads it.
    pub(crate) fn add_power(&mut self, slot: usize, value: i32) {
        if !self.power_can_change() {
            return;
        }
        let side = self.players[slot].side;
        let leader = &self.players[self.players.leader_of(side)].cells;
        let power = leader[cell::POWER]
            .saturating_add(value)
            .clamp(0, leader[cell::POWER_MAXIMUM]);
        self.set_side_power(side, power);
    }

    /// Gives `side` `power`: its leader's, which every player of the side, helpers too, reads.
    pub(crate) fn set_side_power(&mut self, side: usize, power: i32) {
        let leader = self.players.leader_of(side);
        self.players[leader].cells[cell::POWER] = power;
        for other in 0..self.players.reach() {
            let player = &mut self.players[other];
            if player.in_use && player.side == side {
                player.cells[cell::POWER] = power;
            }
        }
    }

    /// Turns `slot` towards its opponent if it is behind, as `facep2` does. No animation comes of
    /// it.
    ///
    /// Follows Ikemen-GO: the opponent is its `P2`, or with none, as when every opponent lies
    /// knocked out, the last it had, while that one is in the fight. It turns only when that one is
    /// strictly behind it, so not at its very place; a character older than 1.0 measures that in
    /// whole units of its own, as its `P2Dist X` does.
    pub(crate) fn face_opponent(&mut self, slot: usize) {
        let player = &self.players[slot];
        let Some(faced) = player.faced_opponent(self.players) else {
            return;
        };
        let behind = if self.character_of(slot).plays_by_older_rules() {
            let ahead = (self.players[faced].position.x - player.position.x) * player.facing.sign() as f64;
            (ahead / self.running_scale(slot)).trunc() < 0.0
        } else {
            self.is_behind(slot, faced)
        };
        if behind {
            self.flip_facing(slot);
        }
    }

    pub(crate) fn flip_facing(&mut self, slot: usize) {
        let player = &mut self.players[slot];
        let facing: Facing = player.facing.turned();
        player.set_facing(facing);
    }

    /// Whether `other` is strictly behind `slot`, by where they are and nothing else.
    pub(crate) fn is_behind(&self, slot: usize, other: usize) -> bool {
        let player = &self.players[slot];
        let other = &self.players[other];
        (player.position.x - other.position.x) * player.facing.sign() as f64 > 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_controller_waits_as_its_persistent_says() {
        assert_eq!(wait_of(Persistence::EveryTick), 1);
        assert_eq!(wait_of(Persistence::Every(3)), 3);
        assert_eq!(wait_of(Persistence::OnceInState), i32::MAX, "for the rest of the state");
    }

    #[test]
    fn a_controller_held_for_the_rest_of_its_state_never_comes_back_within_it() {
        let fired_at: i32 = 40;
        let held_until = fired_at.saturating_add(wait_of(Persistence::OnceInState));
        let held = cell::persistence_tick(cell::persistence_cell_value(held_until));
        assert!(i32::MAX - 1 < held, "no clock of the state reaches it");
    }
}
