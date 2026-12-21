//! What each kind of controller does when it fires, one family to a function.

use mugen_expressions::{cell, ExpressionId, MoveType, FLOAT_VARIABLE_COUNT};
use mugen_geometry::{GameVector, Vec2};
use mugen_sounds::SoundId;
use mugen_stages::ZoomRequest;
use mugen_states::{
    ActionSource, AnimationChange, AxisParameters, CharacterStates, ClipboardValue, ControllerKind, PauseParameters,
    PlaySoundParameters, ScreenBoundParameters, SoundPanParameters, SoundReference, StateChange, StateController,
    StateTypeChange, SuperPauseParameters, VariableKind, VariableRangeWrite, VariableWrite, WidthParameters,
    ZoomParameters,
};

use crate::explod::{Explod, ExplodAnimations, PlayerInSlot, DEFAULT_SPRITE_PRIORITY};
use crate::fight_pause::{PauseKind, RunningPause, RunningSuperPause};
use crate::fight_sound::sound_screen_x;
use crate::fight_sound::PERCENT;
use crate::fight_tick::FightTick;
use crate::player::{RANDOM_QUOTE, SYSTEM_FLOAT_VARIABLE_COUNT};
use crate::{FightSound, FightSoundChannel, FightSoundFile, FightSoundPan, FightSoundStop, SoundSource, StoppedSounds};

/// What is written as a state number when it is negative: state 0.
const STATE_WHEN_NEGATIVE: i32 = 0;
/// The `anim` of `ChangeState` and `SelfState` that keeps the animation playing. Follows
/// Ikemen-GO.
const KEEP_ANIMATION: i32 = -1;
/// The least `ctrl` of `ChangeState` and `SelfState` that sets control; below it, control stays
/// as it is. Follows Ikemen-GO.
const LEAST_CONTROL_SET: i32 = 0;
/// The range of `VarRandom` when it doesn't say.
const DEFAULT_RANDOM_MAXIMUM: i32 = 1000;
/// `time` of `SuperPause` when it doesn't say. `Pause`'s is none.
const SUPER_PAUSE_DEFAULT_TIME: i32 = 30;
/// The fight's action a super pause shows when it doesn't say. Follows Ikemen-GO, where 1.1's
/// documentation says 30.
pub(crate) const SUPER_PAUSE_DEFAULT_ACTION: i32 = 100;
/// A player's channels, of which a sound may name one.
const CHANNELS: std::ops::RangeInclusive<i32> = 0..=31;
/// The channel `StopSnd` names for every sound.
const ALL_CHANNELS: i32 = -1;
/// What a sound's group is when it doesn't say, or says it wants none.
const NO_SOUND_GROUP: i32 = -1;
pub(crate) const FULL_VOLUME_SCALE: f32 = 100.0;
/// `Zoom`'s `scale` when it isn't written, or isn't above 0. Follows Ikemen-GO, where a scale
/// below 1 shows more than the camera does.
const ZOOM_DEFAULT_SCALE: f32 = 1.0;
/// `Zoom`'s `lag` when it isn't written, or is out of [`ZOOM_LAGS`]. Follows Ikemen-GO.
const ZOOM_DEFAULT_LAG: f32 = 0.0;
/// The `lag`s `Zoom` takes. Follows Ikemen-GO.
const ZOOM_LAGS: std::ops::RangeInclusive<f32> = 0.0..=1.0;

/// Whether a controller ended the list it ran from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ControllerResult {
    Continue,
    ChangedState,
}

/// Which of `count` variables `VarRangeSet` sets from `first` to `last`, both included: none when
/// `first` is below 0 or past `last`, and those up to the last there is when `last` is past it.
/// Follows Ikemen-GO, whose variables have no last one, so a range past them sets every one in it.
fn variable_range(first: i32, last: i32, count: usize) -> Option<std::ops::Range<usize>> {
    if first < 0 || first > last {
        return None;
    }
    let start = first as usize;
    let end = (last as usize).saturating_add(1).min(count);
    (start < end).then_some(start..end)
}

/// A sound's position from the middle of the screen, `x` game units, as the whole number a sound
/// keeps: the nearest. Follows Ikemen-GO, which works a sound's position out to the end before
/// anything is made whole.
fn whole_sound_x(x: f64) -> i32 {
    x.round() as i32
}

/// The move time a new pause of `kind` gives its player, `given` once out-of-range values count
/// as nothing, while the pause `in_force` (if any) holds the fight. Follows Ikemen-GO: a pause of
/// the same kind already in force takes a tick off what is given.
fn move_time_given_while(given: i32, kind: PauseKind, in_force: Option<PauseKind>) -> i32 {
    if in_force == Some(kind) && given > 0 {
        given - 1
    } else {
        given
    }
}

impl crate::fight_tick::FightWorld<'_> {
    /// How far a player is from the middle of the screen, in whole game units.
    fn distance_from_screen_middle(&self, slot: usize) -> i32 {
        self.screen_x_from(slot, 0.0)
    }

    /// Where `offset` game units right of a player is, from the middle of the screen, in whole
    /// game units: from where the camera looks, as every sound of the fight is.
    pub(crate) fn screen_x_from(&self, slot: usize, offset: f64) -> i32 {
        sound_screen_x(self.players[slot].position.x, offset, self.camera.position().x)
    }

    /// Where a sound panned `pan` sounds from, from the middle of the screen, in whole game units.
    /// Follows Ikemen-GO: `pan` is in the units of the state the player runs, toward where it
    /// faces, from the player; an `abspan` is in game units from the middle of the screen.
    fn panned_sound_x(&self, slot: usize, pan: f64, absolute: bool) -> i32 {
        match self.panned_sound_source(slot, pan, absolute) {
            SoundSource::Player { offset, .. } => self.screen_x_from(slot, offset),
            SoundSource::Screen => whole_sound_x(pan),
        }
    }

    /// What a sound panned `pan` sounds from while it plays: the player, `pan` toward where it
    /// faces in the units of the state it runs, or, for an `abspan`, the screen. Follows
    /// Ikemen-GO.
    fn panned_sound_source(&self, slot: usize, pan: f64, absolute: bool) -> SoundSource {
        if absolute {
            return SoundSource::Screen;
        }
        let facing = self.players[slot].facing.sign() as f64;
        self.sound_from_player(slot, pan * self.running_scale(slot) * facing)
    }

    /// What a sound `offset` game units right of the player in `slot` sounds from: that player,
    /// whom it follows while it plays.
    pub(crate) fn sound_from_player(&self, slot: usize, offset: f64) -> SoundSource {
        SoundSource::Player {
            player: PlayerInSlot::of(self.players, slot),
            offset,
        }
    }

    /// Asks for a sound at `x` from the middle of the screen, which follows the player in `slot`
    /// where it stands unless `finish` says otherwise. A character's own sounds go by how loud
    /// the character says it is, and the fight's don't.
    pub(crate) fn request_sound(
        &mut self,
        slot: usize,
        from_fight: bool,
        sound: SoundId,
        volume_scale: f32,
        x: i32,
        finish: impl FnOnce(&mut FightSound),
    ) {
        let (file, character_scale) = if from_fight {
            (FightSoundFile::Common, FULL_VOLUME_SCALE)
        } else {
            (
                FightSoundFile::Character(self.players[slot].character),
                self.character_of(slot).constants.volume_scale,
            )
        };
        let mut request = FightSound {
            tick: self.tick,
            file,
            sound,
            channel: None,
            low_priority: false,
            volume: volume_scale / PERCENT * character_scale / PERCENT,
            frequency_multiplier: 1.0,
            looping: false,
            screen_x: x,
            source: self.sound_from_player(slot, 0.0),
            order: self.next_sound_order(),
        };
        finish(&mut request);
        self.sounds.push(request);
    }

    /// Stops `stopped`, and takes back what this tick asked for of it.
    pub(crate) fn stop_sounds(&mut self, stopped: StoppedSounds) {
        let stop = FightSoundStop {
            tick: self.tick,
            stopped,
        };
        self.sounds.retain(|sound| !stop.silences(sound));
        self.sound_stops.push(stop);
    }

    /// The [`order`](FightSound::order) of the next sound or pan a player asks for this tick.
    pub(crate) fn next_sound_order(&mut self) -> u16 {
        let order = self.sound_requests;
        // Short of the fight's own, which come after every request.
        self.sound_requests = (order + 1).min(crate::fight_sound::AFTER_EVERY_REQUEST - 1);
        order
    }
}

impl FightTick<'_> {
    /// One dispatch per controller that fires. Few do on a tick, unlike the tests that say so,
    /// which is why those don't dispatch at all.
    pub(crate) fn run_controller(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        controller: &StateController,
    ) -> ControllerResult {
        match controller.kind {
            ControllerKind::ChangeState(change) => return self.change_state_by(slot, states, change, false),
            ControllerKind::SelfState(change) => return self.change_state_by(slot, states, change, true),
            ControllerKind::ChangeAnimation(change) => {
                let own = self.world.players[slot].character;
                self.change_animation(slot, states, change, own)
            }
            ControllerKind::ChangeAnimation2(change) => {
                let owner = self.world.players[slot].state_owner;
                self.change_animation(slot, states, change, owner)
            }
            ControllerKind::ControlSet { value } => {
                let value = self.evaluate_int(slot, states, value);
                self.world.players[slot].cells[cell::CONTROL] = (value != 0) as i32;
            }
            ControllerKind::VelocitySet(axes) => self.velocity_set(slot, states, axes),
            ControllerKind::VelocityAdd(axes) => self.velocity_add(slot, states, axes),
            ControllerKind::VelocityMultiply(axes) => self.velocity_multiply(slot, states, axes),
            ControllerKind::PositionSet(axes) => self.position_set(slot, states, axes),
            ControllerKind::PositionAdd(axes) => self.position_add(slot, states, axes),
            ControllerKind::PositionFreeze { value } => {
                let frozen = value.is_none_or(|value| self.evaluate_int(slot, states, value) != 0);
                self.world.players[slot].position_frozen = frozen;
            }
            ControllerKind::StateTypeSet(change) => self.state_type_set(slot, change),
            ControllerKind::Turn => self.world.flip_facing(slot),
            ControllerKind::VariableSet(write) => self.variable_write(slot, states, write, false),
            ControllerKind::VariableAdd(write) => self.variable_write(slot, states, write, true),
            ControllerKind::VariableRandom {
                index,
                range_low,
                range_high,
            } => self.variable_random(slot, states, index, range_low, range_high),
            ControllerKind::VariableRangeSet(write) => self.variable_range_set(slot, states, write),
            ControllerKind::Width(parameters) => self.width(slot, states, parameters),
            ControllerKind::SpritePriority { value } => {
                let value = value.map_or(0, |value| self.evaluate_int(slot, states, value));
                self.world.players[slot].sprite_priority = value;
            }
            ControllerKind::AssertSpecial(assertions) => {
                self.world.players[slot].assertions.add(assertions);
                self.world.assertions.add(assertions);
            }
            ControllerKind::ScreenBound(parameters) => self.screen_bound(slot, states, parameters),
            ControllerKind::Zoom(parameters) => self.zoom(slot, states, parameters),
            ControllerKind::PlayerPush { value } => {
                let pushes = self.evaluate_int(slot, states, value) != 0;
                self.world.players[slot].pushes_players = pushes;
            }
            ControllerKind::Gravity => {
                let scale = self.world.scale_of(slot);
                let acceleration = self.world.character_of(slot).constants.y_acceleration as f64;
                self.world.players[slot].velocity.y += acceleration * scale;
            }
            ControllerKind::Offset(axes) => self.offset(slot, states, axes),
            ControllerKind::PlaySound(parameters) => self.play_sound(slot, states, parameters),
            ControllerKind::StopSound { channel } => self.stop_sound(slot, states, channel),
            ControllerKind::SoundPan(parameters) => self.sound_pan(slot, states, parameters),
            ControllerKind::Pause(parameters) => {
                self.world.pauses.pause = Some(self.read_pause(slot, states, PauseKind::Pause, parameters, 0));
            }
            ControllerKind::SuperPause(parameters) => self.super_pause(slot, states, parameters),
            ControllerKind::PowerAdd { value } => {
                let value = self.evaluate_int(slot, states, value);
                self.world.add_power(slot, value);
            }
            ControllerKind::PowerSet { value } => {
                let value = self.evaluate_int(slot, states, value);
                let power = self.world.players[slot].power();
                self.world.add_power(slot, value.saturating_sub(power));
            }
            ControllerKind::HitDefinition(index) | ControllerKind::ReversalDefinition(index) => {
                self.hit_definition(slot, states, index)
            }
            ControllerKind::HitBy(parameters) => self.hit_by(slot, states, parameters),
            ControllerKind::HitOverride(parameters) => self.hit_override(slot, states, parameters),
            ControllerKind::HitVelocitySet(axes) => self.hit_velocity_set(slot, states, axes),
            ControllerKind::HitFallVelocity => self.hit_fall_velocity(slot),
            ControllerKind::HitFallDamage => self.hit_fall_damage(slot),
            ControllerKind::HitFallSet(parameters) => self.hit_fall_set(slot, states, parameters),
            ControllerKind::AttackDistance { value } => self.attack_distance(slot, states, value),
            ControllerKind::AttackMultiplierSet { value } => self.attack_multiplier_set(slot, states, value),
            ControllerKind::DefenceMultiplierSet { value } => self.defence_multiplier_set(slot, states, value),
            ControllerKind::LifeAdd(parameters) => self.life_add(slot, states, parameters),
            ControllerKind::LifeSet { value } => self.life_set(slot, states, value),
            ControllerKind::MoveHitReset => self.move_hit_reset(slot),
            ControllerKind::HitAdd { value } => self.hit_add(slot, states, value),
            ControllerKind::TargetBind(parameters) => self.target_bind(slot, states, parameters),
            ControllerKind::BindToTarget(parameters) => self.bind_to_target(slot, states, parameters),
            ControllerKind::TargetState { value, id } => {
                self.target_state(slot, states, value, id);
            }
            ControllerKind::TargetLifeAdd { life, id } => self.target_life_add(slot, states, life, id),
            ControllerKind::TargetPowerAdd { value, id } => self.target_power_add(slot, states, value, id),
            ControllerKind::TargetFacing { value, id } => self.target_facing(slot, states, value, id),
            ControllerKind::TargetVelocitySet { axes, id } => self.target_velocity(slot, states, axes, id, false),
            ControllerKind::TargetVelocityAdd { axes, id } => self.target_velocity(slot, states, axes, id, true),
            ControllerKind::TargetDrop(parameters) => self.target_drop(slot, states, parameters),
            ControllerKind::Explod(index) => self.make_explod(slot, states, index),
            ControllerKind::ModifyExplod(index) => self.modify_explods(slot, states, index),
            ControllerKind::RemoveExplod { id } => self.remove_explods(slot, states, id),
            ControllerKind::ExplodBindTime { id, time } => self.explod_bind_time(slot, states, id, time),
            ControllerKind::PaletteEffect(index) => self.palette_effect(slot, states, index),
            ControllerKind::BackgroundPaletteEffect(index) => self.background_palette_effect(slot, states, index),
            ControllerKind::AllPaletteEffect(index) => self.all_palette_effect(slot, states, index),
            ControllerKind::EnvironmentColor(ref parameters) => self.environment_color(slot, states, parameters),
            ControllerKind::Trans(parameters) => self.trans(slot, states, parameters),
            ControllerKind::AngleDraw(parameters) => self.angle_draw(slot, states, parameters),
            ControllerKind::AngleSet { value } => self.change_angle(slot, states, value, |_, value| value),
            ControllerKind::AngleAdd { value } => self.change_angle(slot, states, value, |angle, value| angle + value),
            ControllerKind::AngleMultiply { value } => {
                self.change_angle(slot, states, value, |angle, value| angle * value)
            }
            ControllerKind::VictoryQuote { value } => self.victory_quote(slot, states, value),
            ControllerKind::EnvironmentShake(parameters) => self.environment_shake(slot, states, &parameters),
            ControllerKind::FallEnvironmentShake => self.fall_environment_shake(slot),
            ControllerKind::GameMakeAnim(parameters) => self.game_make_anim(slot, states, parameters),
            ControllerKind::MakeDust(parameters) => self.make_dust(slot, states, &parameters),
            ControllerKind::RemapPalette(parameters) => self.remap_palette(slot, states, &parameters),
            ControllerKind::ForceFeedback(index) => self.force_feedback(slot, states, index),
            ControllerKind::AfterImage(index) => self.start_after_image(slot, states, index),
            ControllerKind::AfterImageTime { time } => self.after_image_time(slot, states, time),
            ControllerKind::Projectile {
                hit_definition,
                projectile,
            } => self.fire_projectile(slot, states, hit_definition, projectile),
            ControllerKind::Helper(index) => self.make_helper(slot, states, index),
            ControllerKind::DestroySelf(parameters) => {
                if self.destroy_self(slot, states, parameters) {
                    return ControllerResult::ChangedState;
                }
            }
            ControllerKind::BindToParent(parameters) => self.bind_to_family(slot, states, parameters, false),
            ControllerKind::BindToRoot(parameters) => self.bind_to_family(slot, states, parameters, true),
            ControllerKind::ParentVariableSet(write) => self.parent_variable_write(slot, states, write, false),
            ControllerKind::ParentVariableAdd(write) => self.parent_variable_write(slot, states, write, true),
            ControllerKind::DisplayToClipboard(index) => self.write_clipboard(slot, states, index, false),
            ControllerKind::AppendToClipboard(index) => self.write_clipboard(slot, states, index, true),
            ControllerKind::ClearClipboard => self.world.clipboards.clear(slot),
            ControllerKind::Null => {}
        }
        ControllerResult::Continue
    }

    /// `DisplayToClipboard`, or `AppendToClipboard` when `appends`: the text with its values,
    /// read in order as the text comes to them, written to the player's clipboard when the fight
    /// keeps clipboards. The values are read either way, as reading one can change the fight.
    fn write_clipboard(&mut self, slot: usize, states: &CharacterStates, index: u32, appends: bool) {
        let parameters = states.clipboard(index);
        // Written into a copy, as reading values needs the rest of the tick.
        let clipboard = self.world.clipboards.writable(slot).map(|clipboard| *clipboard);
        let mut value_of = |value: usize| match parameters.values[value] {
            Some(id) => self.machine.evaluate(&states.program, id, slot, &mut self.world).into(),
            None => ClipboardValue::Integer(0),
        };
        let Some(mut clipboard) = clipboard else {
            // Nothing is kept, so the values are read without writing the text.
            parameters.text.read_values(value_of);
            return;
        };
        if !appends {
            clipboard.clear();
        }
        parameters.text.write(&mut value_of, |byte| clipboard.push(byte));
        if let Some(kept) = self.world.clipboards.writable(slot) {
            *kept = clipboard;
        }
    }

    fn state_number_of(&mut self, slot: usize, states: &CharacterStates, value: ExpressionId) -> i32 {
        let number = self.evaluate_int(slot, states, value);
        if number < 0 {
            STATE_WHEN_NEGATIVE
        } else {
            number
        }
    }

    /// `ChangeState`, or `SelfState` when `to_own_states`, which also takes the player back to its
    /// own states. Follows Ikemen-GO: `value`, `ctrl` and `anim` are worked out first, in the
    /// state it leaves; then the engine may turn a root player to face its opponent, as for any
    /// change of state, then `anim` plays its own action, `ctrl` sets control, and the state
    /// changes, which ends the list it ran from.
    fn change_state_by(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        change: StateChange,
        to_own_states: bool,
    ) -> ControllerResult {
        let number = self.state_number_of(slot, states, change.value);
        let control = change.control.map(|control| self.evaluate_int(slot, states, control));
        let animation = change
            .animation
            .map(|animation| self.evaluate_int(slot, states, animation));
        self.world.turn_on_change_of_state(slot);
        if let Some(animation) = animation.filter(|animation| *animation != KEEP_ANIMATION) {
            self.world.change_animation(slot, animation, 0);
        }
        if let Some(control) = control.filter(|control| *control >= LEAST_CONTROL_SET) {
            self.world.players[slot].cells[cell::CONTROL] = (control != 0) as i32;
        }
        if to_own_states {
            let player = &mut self.world.players[slot];
            player.state_owner = player.character;
        }
        self.world.change_state(slot, number);
        ControllerResult::ChangedState
    }

    /// `ChangeAnim` plays the player's own action, and `ChangeAnim2` its state owner's.
    fn change_animation(&mut self, slot: usize, states: &CharacterStates, change: AnimationChange, owner: usize) {
        let number = self.evaluate_int(slot, states, change.value).max(0);
        let element = change
            .element
            .map_or(0, |element| self.evaluate_int(slot, states, element));
        self.world.change_animation_of(slot, owner, number, element);
    }

    fn velocity_set(&mut self, slot: usize, states: &CharacterStates, axes: AxisParameters) {
        let scale = self.world.running_scale(slot);
        if let Some(x) = axes.x {
            let value = self.evaluate_float(slot, states, x);
            let player = &mut self.world.players[slot];
            player.velocity.x = value * player.facing.sign() as f64 * scale;
        }
        if let Some(y) = axes.y {
            self.world.players[slot].velocity.y = self.evaluate_float(slot, states, y) * scale;
        }
    }

    fn velocity_add(&mut self, slot: usize, states: &CharacterStates, axes: AxisParameters) {
        let scale = self.world.running_scale(slot);
        if let Some(x) = axes.x {
            let value = self.evaluate_float(slot, states, x);
            let player = &mut self.world.players[slot];
            player.velocity.x += value * player.facing.sign() as f64 * scale;
        }
        if let Some(y) = axes.y {
            self.world.players[slot].velocity.y += self.evaluate_float(slot, states, y) * scale;
        }
    }

    fn velocity_multiply(&mut self, slot: usize, states: &CharacterStates, axes: AxisParameters) {
        if let Some(x) = axes.x {
            self.world.players[slot].velocity.x *= self.evaluate_float(slot, states, x);
        }
        if let Some(y) = axes.y {
            self.world.players[slot].velocity.y *= self.evaluate_float(slot, states, y);
        }
    }

    /// `PosSet` x is from where the camera looks.
    fn position_set(&mut self, slot: usize, states: &CharacterStates, axes: AxisParameters) {
        let scale = self.world.running_scale(slot);
        if let Some(x) = axes.x {
            let value = self.evaluate_float(slot, states, x) * scale + self.world.camera.position().x;
            self.world.players[slot].position.x = value;
        }
        if let Some(y) = axes.y {
            self.world.players[slot].position.y = self.evaluate_float(slot, states, y) * scale;
        }
    }

    fn position_add(&mut self, slot: usize, states: &CharacterStates, axes: AxisParameters) {
        let scale = self.world.running_scale(slot);
        if let Some(x) = axes.x {
            let value = self.evaluate_float(slot, states, x);
            let player = &mut self.world.players[slot];
            player.position.x += value * player.facing.sign() as f64 * scale;
        }
        if let Some(y) = axes.y {
            self.world.players[slot].position.y += self.evaluate_float(slot, states, y) * scale;
        }
    }

    /// `VictoryQuote`: the side's player keeps the quote it says if it wins; a helper's does
    /// nothing.
    fn victory_quote(&mut self, slot: usize, states: &CharacterStates, value: Option<ExpressionId>) {
        if self.world.players[slot].helper.is_some() {
            return;
        }
        let quote = value.map_or(RANDOM_QUOTE, |value| self.evaluate_int(slot, states, value));
        self.world.players[slot].victory_quote = quote;
    }

    fn state_type_set(&mut self, slot: usize, change: StateTypeChange) {
        if let Some(state_type) = change.state_type {
            self.world.set_state_type_cell(slot, state_type);
        }
        if let Some(move_type) = change.move_type {
            self.world.players[slot].cells[cell::MOVE_TYPE] = cell::move_type_number(move_type);
        }
        if let Some(physics) = change.physics {
            self.world.players[slot].physics = physics;
        }
    }

    /// Writes or adds to a variable of `slot`'s. An index out of range does nothing. The index is
    /// worked out first, and what is written into an int is cut to one.
    fn variable_write(&mut self, slot: usize, states: &CharacterStates, write: VariableWrite, adds: bool) {
        self.variable_write_into(slot, slot, states, write, adds);
    }

    /// Writes or adds to a variable of `written`'s, from what `slot` works out.
    pub(crate) fn variable_write_into(
        &mut self,
        slot: usize,
        written: usize,
        states: &CharacterStates,
        write: VariableWrite,
        adds: bool,
    ) {
        let index = self.evaluate_int(slot, states, write.index);
        let Some(variable) = VariableSlot::of(write.kind, index) else {
            return;
        };
        let value = self
            .machine
            .evaluate(&states.program, write.value, slot, &mut self.world);
        let player = &mut self.world.players[written];
        match variable {
            VariableSlot::Cell(cell) => {
                let value = value.to_int();
                player.cells[cell] = if adds {
                    player.cells[cell].wrapping_add(value)
                } else {
                    value
                };
            }
            VariableSlot::Float(index) => {
                let value = value.to_float();
                let variable = &mut player.float_variables[index];
                *variable = if adds { *variable + value } else { value };
            }
            VariableSlot::SystemFloat(index) => {
                let value = value.to_float();
                let variable = &mut player.system_float_variables[index];
                *variable = if adds { *variable + value } else { value };
            }
        }
    }

    fn variable_random(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        index: ExpressionId,
        range_low: Option<ExpressionId>,
        range_high: Option<ExpressionId>,
    ) {
        // Follows Ikemen-GO: `v`, then `range`, are read before `v` is checked, so a `range` that
        // changes something does so even when `v` names no variable.
        let index = self.evaluate_int(slot, states, index);
        let low = range_low.map_or(0, |low| self.evaluate_int(slot, states, low));
        let high = range_high.map_or(DEFAULT_RANDOM_MAXIMUM, |high| self.evaluate_int(slot, states, high));
        let Some(VariableSlot::Cell(cell)) = VariableSlot::of(VariableKind::Int, index) else {
            return;
        };
        let (low, high) = if low <= high { (low, high) } else { (high, low) };
        let value = self.world.random.new_int(low, high);
        self.world.players[slot].cells[cell] = value;
    }

    /// `VarRangeSet`, which leaves system variables alone. `first` defaults to 0 and `last` to the
    /// last variable of its kind, as the docs say.
    ///
    /// Follows Ikemen-GO: `first`, `last`, then `value` or `fvalue` are worked out in that order,
    /// the value whatever the range, so what it changes as it is worked out changes even when
    /// the range sets nothing. See [`variable_range`] for which variables it sets.
    fn variable_range_set(&mut self, slot: usize, states: &CharacterStates, write: VariableRangeWrite) {
        let count = match write.kind {
            VariableKind::Float => FLOAT_VARIABLE_COUNT,
            _ => cell::VARIABLE_COUNT,
        };
        let first = write.first.map_or(0, |first| self.evaluate_int(slot, states, first));
        let last = write
            .last
            .map_or(count as i32 - 1, |last| self.evaluate_int(slot, states, last));
        let range = variable_range(first, last, count);
        match write.kind {
            VariableKind::Float => {
                let value = self.evaluate_float(slot, states, write.value) as f32;
                if let Some(range) = range {
                    self.world.players[slot].float_variables[range].fill(value);
                }
            }
            _ => {
                let value = self.evaluate_int(slot, states, write.value);
                if let Some(range) = range {
                    let variables = cell::FIRST_VARIABLE + range.start..cell::FIRST_VARIABLE + range.end;
                    self.world.players[slot].cells[variables].fill(value);
                }
            }
        }
    }

    fn play_sound(&mut self, slot: usize, states: &CharacterStates, parameters: PlaySoundParameters) {
        let read_int = |id: Option<ExpressionId>, or: i32, tick: &mut Self| {
            id.map_or(or, |id| tick.evaluate_int(slot, states, id))
        };
        let read_float = |id: Option<ExpressionId>, or: f32, tick: &mut Self| {
            id.map_or(or, |id| tick.evaluate_float(slot, states, id) as f32)
        };
        let channel = read_int(parameters.channel, -1, self);
        let sound = self.sound_id(slot, states, parameters.sound);
        let volume_scale = read_float(parameters.volume_scale, FULL_VOLUME_SCALE, self);
        let low_priority = read_int(parameters.low_priority, 0, self) != 0;
        let frequency_multiplier = read_float(parameters.frequency_multiplier, 1.0, self);
        let looping = read_int(parameters.looping, 0, self) != 0;
        let pan = read_float(parameters.pan, 0.0, self);
        let Some(sound) = sound else {
            return;
        };
        let x = self.world.panned_sound_x(slot, pan as f64, parameters.pan_is_absolute);
        let source = self
            .world
            .panned_sound_source(slot, pan as f64, parameters.pan_is_absolute);
        let channel = CHANNELS.contains(&channel).then(|| FightSoundChannel {
            player: PlayerInSlot::of(self.world.players, slot),
            number: channel as u8,
        });
        self.world
            .request_sound(slot, parameters.sound.from_fight, sound, volume_scale, x, |request| {
                request.source = source;
                request.channel = channel;
                request.low_priority = low_priority;
                request.frequency_multiplier = frequency_multiplier;
                request.looping = looping;
            });
    }

    /// `SndPan`: pans what plays on one of the player's channels, or on every one of them for a
    /// channel below 0, in one request either way. Follows Ikemen-GO: all it says is worked out
    /// first, and it pans only the player's own channels, as `PlaySnd` pans.
    fn sound_pan(&mut self, slot: usize, states: &CharacterStates, parameters: SoundPanParameters) {
        let channel = self.evaluate_int(slot, states, parameters.channel);
        let pan = parameters.pan.map_or(0.0, |pan| self.evaluate_float(slot, states, pan));
        let channel = if channel < 0 {
            None
        } else if CHANNELS.contains(&channel) {
            Some(channel as u8)
        } else {
            return;
        };
        let screen_x = self.world.panned_sound_x(slot, pan, parameters.pan_is_absolute);
        let source = self.world.panned_sound_source(slot, pan, parameters.pan_is_absolute);
        let order = self.world.next_sound_order();
        self.world.sound_pans.push(FightSoundPan {
            tick: self.world.tick,
            player: PlayerInSlot::of(self.world.players, slot),
            channel,
            screen_x,
            source,
            order,
        });
    }

    /// Stops what plays on one of the player's channels, or every sound of the fight for -1, as
    /// the docs say: other players' too. Any other number stops nothing.
    fn stop_sound(&mut self, slot: usize, states: &CharacterStates, channel: ExpressionId) {
        let channel = self.evaluate_int(slot, states, channel);
        let stopped = if channel == ALL_CHANNELS {
            StoppedSounds::All
        } else if CHANNELS.contains(&channel) {
            StoppedSounds::Channel(FightSoundChannel {
                player: PlayerInSlot::of(self.world.players, slot),
                number: channel as u8,
            })
        } else {
            return;
        };
        self.world.stop_sounds(stopped);
    }

    /// A sound's numbers, unless it says it wants none.
    fn sound_id(&mut self, slot: usize, states: &CharacterStates, sound: SoundReference) -> Option<SoundId> {
        let group = sound
            .group
            .map_or(NO_SOUND_GROUP, |id| self.evaluate_int(slot, states, id));
        let number = sound.number.map_or(0, |id| self.evaluate_int(slot, states, id));
        (group > NO_SOUND_GROUP && number >= 0).then_some(SoundId::new(group, number))
    }

    /// Works out a pause of `kind` that the player in `slot` makes, and gives that player its time
    /// to move in it.
    fn read_pause(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        kind: PauseKind,
        parameters: PauseParameters,
        default_time: i32,
    ) -> RunningPause {
        let read = |id: Option<ExpressionId>, or: i32, tick: &mut Self| {
            id.map_or(or, |id| tick.evaluate_int(slot, states, id))
        };
        // What is out of range counts as nothing.
        let time = read(parameters.time, default_time, self).max(0);
        let move_time = read(parameters.move_time, 0, self);
        let pauses_background = read(parameters.pause_background, 1, self) != 0;
        let end_command_buffer_time = read(parameters.end_command_buffer_time, 0, self);
        let given = if (0..=time).contains(&move_time) { move_time } else { 0 };
        let in_force = self.world.pauses.in_force;
        *self.world.players[slot].move_times.in_kind_mut(kind) = move_time_given_while(given, kind, in_force);
        RunningPause {
            time,
            pauses_background,
            end_command_buffer_time: if (0..=time).contains(&end_command_buffer_time) {
                end_command_buffer_time
            } else {
                0
            },
        }
    }

    /// `SuperPause`. Follows Ikemen-GO, in its order: the pause's `time`, `movetime`, `pausebg`
    /// and `endcmdbuftime`; `darken`; `anim` and `pos`, whose effect shows at once; `p2defmul`,
    /// 0 or less for `Super.TargetDefenceMul`; `poweradd`, added as it is worked out; `unhittable`;
    /// then `sound`, asked for as it is worked out. What it does to the player and its targets
    /// comes once all of it is worked out: unhittable for the pause's time and a tick more, as the
    /// pause holds the fight from the next tick, and its targets' defence.
    ///
    /// Its sound is heard as a `PlaySnd` with nothing but its sound written: from the player, on
    /// no channel, as loud as its file says. An `S` before its group takes it from the player's own
    /// sounds, else from the fight's.
    fn super_pause(&mut self, slot: usize, states: &CharacterStates, parameters: SuperPauseParameters) {
        let pause = self.read_pause(
            slot,
            states,
            PauseKind::SuperPause,
            parameters.pause,
            SUPER_PAUSE_DEFAULT_TIME,
        );
        let darkens = parameters
            .darken
            .is_none_or(|darken| self.evaluate_int(slot, states, darken) != 0);
        self.world.pauses.super_pause = Some(RunningSuperPause {
            pause,
            darkened_by: darkens.then_some(slot),
        });
        self.show_super_pause_animation(slot, states, &parameters);
        let target_defence_multiplier = parameters
            .target_defence_multiplier
            .map(|multiplier| self.evaluate_float(slot, states, multiplier))
            .filter(|multiplier| *multiplier > 0.0)
            .unwrap_or(self.world.rules.super_target_defence_multiplier as f64);
        if let Some(power) = parameters.power_add {
            let power = self.evaluate_int(slot, states, power);
            self.world.add_power(slot, power);
        }
        let unhittable = parameters
            .unhittable
            .is_none_or(|unhittable| self.evaluate_int(slot, states, unhittable) != 0);
        if let Some(sound) = self.sound_id(slot, states, parameters.sound) {
            let x = self.world.distance_from_screen_middle(slot);
            self.world
                .request_sound(slot, parameters.sound.from_fight, sound, FULL_VOLUME_SCALE, x, |_| {});
        }
        if unhittable {
            let starting_tick = i32::from(pause.time > 0);
            self.world.players[slot].get_hit.unhittable_time = pause.time.saturating_add(starting_tick);
        }
        self.weaken_targets_defence(slot, target_defence_multiplier);
    }

    /// What a super pause's `p2defmul` does to its player's targets. Follows Ikemen-GO: 1 changes
    /// nothing; any other multiplies the defence of every player of the other sides that is being
    /// hit, guarding included, on top of what earlier super pauses gave. It lasts as long as that
    /// player is being hit, through its guard states too, and goes once it isn't.
    fn weaken_targets_defence(&mut self, slot: usize, multiplier: f64) {
        if multiplier == 1.0 {
            return;
        }
        let side = self.world.players[slot].side;
        for other in 0..self.world.players.reach() {
            let player = &mut self.world.players[other];
            if player.in_use && player.side != side && player.move_type() == MoveType::BeingHit {
                // What it takes of a hit goes down as its defence goes up.
                player.get_hit.defence_multiplier /= multiplier as f32;
            }
        }
    }

    /// A super pause's `anim`, shown `pos` from the player's axis, toward where it faces, in the
    /// units of the state it runs. Follows Ikemen-GO: nothing for a negative action, and else it
    /// is drawn on top in its own colours, moves through every pause, and goes once its action
    /// has played, as a hit's spark does.
    fn show_super_pause_animation(&mut self, slot: usize, states: &CharacterStates, parameters: &SuperPauseParameters) {
        let number = parameters
            .animation
            .number
            .map_or(SUPER_PAUSE_DEFAULT_ACTION, |number| {
                self.evaluate_int(slot, states, number)
            });
        let [x, y] = parameters
            .position
            .map(|value| value.map_or(0.0, |value| self.evaluate_float(slot, states, value)));
        if number < 0 {
            return;
        }
        let (animations, scale) = match parameters.animation.source {
            ActionSource::Fight => (ExplodAnimations::Fight, self.world.effects_scale()),
            ActionSource::Character => (
                ExplodAnimations::Character(self.world.players[slot].character),
                self.world.scale_of(slot),
            ),
        };
        let file = match animations {
            ExplodAnimations::Fight => &self.world.data.fight_screen.effects,
            ExplodAnimations::Character(character) => &self.world.data.characters[character].animations,
        };
        let Some(index) = file.index_of(number) else {
            return;
        };
        let action_time = file.at(index).total_time_or_never();
        let running_scale = self.world.running_scale(slot);
        let player = &self.world.players[slot];
        let offset = GameVector::new(x * running_scale * player.facing.sign() as f64, y * running_scale);
        // It plays as a hit's spark does, but over them. Follows Ikemen-GO.
        let charge = Explod {
            sprite_priority: DEFAULT_SPRITE_PRIORITY,
            ..Explod::hit_spark(
                animations,
                index,
                action_time,
                player.position + offset,
                player.facing,
                scale,
            )
        };
        self.world.add_explod(charge);
    }

    /// `Width` writes all four widths each time, 0 for any it isn't given.
    fn width(&mut self, slot: usize, states: &CharacterStates, parameters: WidthParameters) {
        let read = |id: Option<ExpressionId>, tick: &mut Self| id.map_or(0, |id| tick.evaluate_int(slot, states, id));
        let edge_front = read(parameters.edge_front, self);
        let edge_back = read(parameters.edge_back, self);
        let player_front = read(parameters.player_front, self);
        let player_back = read(parameters.player_back, self);
        let width = &mut self.world.players[slot].width;
        width.edge_front = edge_front;
        width.edge_back = edge_back;
        width.player_front = player_front;
        width.player_back = player_back;
    }

    /// `ScreenBound` turns all it says off unless it says otherwise.
    fn screen_bound(&mut self, slot: usize, states: &CharacterStates, parameters: ScreenBoundParameters) {
        let read =
            |id: Option<ExpressionId>, tick: &mut Self| id.is_some_and(|id| tick.evaluate_int(slot, states, id) != 0);
        let stays_on_screen = read(parameters.value, self);
        let moves_camera_x = read(parameters.move_camera_x, self);
        let moves_camera_y = read(parameters.move_camera_y, self);
        let player = &mut self.world.players[slot];
        player.stays_on_screen = stays_on_screen;
        player.moves_camera_x = moves_camera_x;
        player.moves_camera_y = moves_camera_y;
    }

    /// `Zoom`: asks the camera for a close-up on this tick. Follows Ikemen-GO: `pos` is in the
    /// units of the state the player runs, 0,0 when it isn't written; a `scale` that isn't above
    /// 0 and a `lag` out of [`ZOOM_LAGS`] are taken as not written.
    fn zoom(&mut self, slot: usize, states: &CharacterStates, parameters: ZoomParameters) {
        let scale = self.world.running_scale(slot);
        let [x, y] = parameters
            .position
            .map(|value| value.map_or(0.0, |value| self.evaluate_float(slot, states, value)) * scale);
        let scale = parameters
            .scale
            .map(|value| self.evaluate_float(slot, states, value) as f32)
            .filter(|value| *value > 0.0)
            .unwrap_or(ZOOM_DEFAULT_SCALE);
        let lag = parameters
            .lag
            .map(|value| self.evaluate_float(slot, states, value) as f32)
            .filter(|value| ZOOM_LAGS.contains(value))
            .unwrap_or(ZOOM_DEFAULT_LAG);
        self.world.camera.request_zoom(ZoomRequest {
            position: Vec2::new(x as f32, y as f32),
            scale,
            lag,
        });
    }

    fn offset(&mut self, slot: usize, states: &CharacterStates, axes: AxisParameters) {
        let scale = self.world.running_scale(slot);
        if let Some(x) = axes.x {
            self.world.players[slot].draw_offset.x = self.evaluate_float(slot, states, x) * scale;
        }
        if let Some(y) = axes.y {
            self.world.players[slot].draw_offset.y = self.evaluate_float(slot, states, y) * scale;
        }
    }
}

/// Where a variable of a kind and index is.
#[derive(Clone, Copy)]
enum VariableSlot {
    Cell(usize),
    Float(usize),
    SystemFloat(usize),
}

impl VariableSlot {
    fn of(kind: VariableKind, index: i32) -> Option<Self> {
        let index = usize::try_from(index).ok()?;
        match kind {
            VariableKind::Int => (index < cell::VARIABLE_COUNT).then_some(Self::Cell(cell::FIRST_VARIABLE + index)),
            VariableKind::SystemInt => {
                (index < cell::SYSTEM_VARIABLE_COUNT).then_some(Self::Cell(cell::FIRST_SYSTEM_VARIABLE + index))
            }
            VariableKind::Float => (index < FLOAT_VARIABLE_COUNT).then_some(Self::Float(index)),
            VariableKind::SystemFloat => (index < SYSTEM_FLOAT_VARIABLE_COUNT).then_some(Self::SystemFloat(index)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_is_placed_at_the_nearest_whole_unit() {
        assert_eq!(whole_sound_x(1.4), 1);
        assert_eq!(whole_sound_x(2.5), 3);
        assert_eq!(whole_sound_x(-2.5), -3);
        assert_eq!(whole_sound_x(-0.4), 0);
    }

    #[test]
    fn a_pause_of_the_kind_in_force_gives_a_tick_less_of_move_time() {
        assert_eq!(move_time_given_while(5, PauseKind::SuperPause, None), 5);
        assert_eq!(
            move_time_given_while(5, PauseKind::SuperPause, Some(PauseKind::Pause)),
            5,
            "another kind"
        );
        assert_eq!(
            move_time_given_while(5, PauseKind::SuperPause, Some(PauseKind::SuperPause)),
            4
        );
        assert_eq!(
            move_time_given_while(0, PauseKind::Pause, Some(PauseKind::Pause)),
            0,
            "never below nothing"
        );
    }

    #[test]
    fn a_variable_range_is_cut_to_the_variables_there_are_and_a_wrong_one_is_none() {
        const COUNT: usize = 60;
        assert_eq!(variable_range(0, 59, COUNT), Some(0..60));
        assert_eq!(variable_range(3, 3, COUNT), Some(3..4));
        assert_eq!(variable_range(50, 70, COUNT), Some(50..60), "cut at the last variable");
        assert_eq!(variable_range(60, 70, COUNT), None, "past every variable");
        assert_eq!(variable_range(-1, 5, COUNT), None, "a first below 0");
        assert_eq!(variable_range(5, 4, COUNT), None, "a first past the last");
        assert_eq!(variable_range(0, i32::MAX, COUNT), Some(0..60));
    }

    #[test]
    fn zoom_takes_lags_from_none_to_all() {
        assert!(ZOOM_LAGS.contains(&0.0) && ZOOM_LAGS.contains(&1.0));
        assert!(!ZOOM_LAGS.contains(&1.5) && !ZOOM_LAGS.contains(&-0.1));
        assert!(!ZOOM_LAGS.contains(&f32::NAN));
    }
}
