//! [`ControllerKind`]: what a controller does when its triggers pass.

use mugen_expressions::ExpressionId;
use mugen_expressions::{MoveType, StateType};

use crate::{
    ActionReference, AngleDrawParameters, Assertions, DestroySelfParameters, DustParameters,
    EnvironmentColorParameters, ExpressionPair, FamilyBindParameters, GameAnimationParameters, PaletteRemapParameters,
    Physics, ShakeParameters, TransParameters,
};

/// `ChangeState` and `SelfState`.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StateChange {
    pub value: ExpressionId,
    pub control: Option<ExpressionId>,
    /// `anim`: the number of the character's action to play, `None` when it isn't written. It is
    /// an expression, as the documentation gives it: a letter before the number, which Ikemen-GO
    /// reads as its own feature, isn't.
    pub animation: Option<ExpressionId>,
}

/// `ChangeAnim` and `ChangeAnim2`.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AnimationChange {
    pub value: ExpressionId,
    pub element: Option<ExpressionId>,
}

/// A controller that writes `x` and `y`, each of which may be left out.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AxisParameters {
    pub x: Option<ExpressionId>,
    pub y: Option<ExpressionId>,
}

/// `StateTypeSet`. What isn't written stays.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StateTypeChange {
    pub state_type: Option<StateType>,
    pub move_type: Option<MoveType>,
    pub physics: Option<Physics>,
}

/// The four kinds of variables.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum VariableKind {
    Int,
    Float,
    SystemInt,
    SystemFloat,
}

/// `VarSet` and `VarAdd`.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct VariableWrite {
    pub kind: VariableKind,
    pub index: ExpressionId,
    pub value: ExpressionId,
}

/// `VarRangeSet`.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct VariableRangeWrite {
    pub kind: VariableKind,
    pub value: ExpressionId,
    pub first: Option<ExpressionId>,
    pub last: Option<ExpressionId>,
}

/// `Width`.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct WidthParameters {
    pub edge_front: Option<ExpressionId>,
    pub edge_back: Option<ExpressionId>,
    pub player_front: Option<ExpressionId>,
    pub player_back: Option<ExpressionId>,
}

/// `ScreenBound`.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ScreenBoundParameters {
    pub value: Option<ExpressionId>,
    pub move_camera_x: Option<ExpressionId>,
    pub move_camera_y: Option<ExpressionId>,
}

/// `Zoom`: a close-up of what the camera shows. No document describes it; this follows
/// Ikemen-GO. A zoom lasts the tick it fires on, so a character holds one by firing it on every
/// tick, and the view goes back to the camera's own once it stops.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ZoomParameters {
    /// `pos`: how far the view moves from where the camera looks, in the player's units. A part
    /// that isn't written is 0, so with neither the view stays where the camera looks.
    pub position: [Option<ExpressionId>; 2],
    /// `scale`: how much closer the view is than the camera's, 1 when it isn't written. A value
    /// of 0 or less is ignored, leaving 1.
    pub scale: Option<ExpressionId>,
    /// `lag`: how slowly the view follows where the zoom asks it to be, from 0, at once, to 1. It
    /// is 0 when it isn't written, and a value outside 0 to 1 is ignored, leaving 0.
    pub lag: Option<ExpressionId>,
}

/// A sound as written: `F7, 0` is one of the fight's, `S7, 0` or `7, 0` the character's.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SoundReference {
    pub from_fight: bool,
    pub group: Option<ExpressionId>,
    pub number: Option<ExpressionId>,
}

/// `PlaySnd`.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PlaySoundParameters {
    pub sound: SoundReference,
    pub volume_scale: Option<ExpressionId>,
    pub channel: Option<ExpressionId>,
    pub low_priority: Option<ExpressionId>,
    pub frequency_multiplier: Option<ExpressionId>,
    pub looping: Option<ExpressionId>,
    pub pan: Option<ExpressionId>,
    /// `abspan`, which counts from the middle of the screen rather than from the player.
    pub pan_is_absolute: bool,
}

/// `SndPan`: a new pan for the sound playing on one of the player's channels.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SoundPanParameters {
    pub channel: ExpressionId,
    /// `pan` or `abspan`, `None` when neither is written.
    pub pan: Option<ExpressionId>,
    /// Whether [`pan`](Self::pan) counts from the middle of the screen (`abspan`) rather than
    /// from the player (`pan`). Follows Ikemen-GO: `abspan` is applied after `pan`, so with both
    /// written it gives the value and counts from the middle of the screen. With neither, the
    /// sound is panned to where the player is, counting from the player.
    pub pan_is_absolute: bool,
}

/// What `Pause` and `SuperPause` share.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PauseParameters {
    pub time: Option<ExpressionId>,
    pub move_time: Option<ExpressionId>,
    pub end_command_buffer_time: Option<ExpressionId>,
    pub pause_background: Option<ExpressionId>,
}

/// `SuperPause`.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SuperPauseParameters {
    pub pause: PauseParameters,
    pub power_add: Option<ExpressionId>,
    pub sound: SoundReference,
    /// What it shows: one of the fight's actions unless an `S` says the character's.
    pub animation: ActionReference,
    /// Where that shows from the player's axis.
    pub position: ExpressionPair,
    pub darken: Option<ExpressionId>,
    /// What the defence of the player's targets is multiplied by while it lasts.
    pub target_defence_multiplier: Option<ExpressionId>,
    pub unhittable: Option<ExpressionId>,
}

/// What a controller does.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ControllerKind {
    ChangeState(StateChange),
    SelfState(StateChange),
    ChangeAnimation(AnimationChange),
    ChangeAnimation2(AnimationChange),
    PlaySound(PlaySoundParameters),
    /// `StopSnd`.
    StopSound {
        channel: ExpressionId,
    },
    /// `SndPan`.
    SoundPan(SoundPanParameters),
    Pause(PauseParameters),
    SuperPause(SuperPauseParameters),
    PowerAdd {
        value: ExpressionId,
    },
    PowerSet {
        value: ExpressionId,
    },
    ControlSet {
        value: ExpressionId,
    },
    VelocitySet(AxisParameters),
    VelocityAdd(AxisParameters),
    VelocityMultiply(AxisParameters),
    PositionSet(AxisParameters),
    PositionAdd(AxisParameters),
    PositionFreeze {
        value: Option<ExpressionId>,
    },
    StateTypeSet(StateTypeChange),
    Turn,
    VariableSet(VariableWrite),
    VariableAdd(VariableWrite),
    VariableRandom {
        index: ExpressionId,
        range_low: Option<ExpressionId>,
        range_high: Option<ExpressionId>,
    },
    VariableRangeSet(VariableRangeWrite),
    Width(WidthParameters),
    SpritePriority {
        value: Option<ExpressionId>,
    },
    AssertSpecial(Assertions),
    ScreenBound(ScreenBoundParameters),
    Zoom(ZoomParameters),
    PlayerPush {
        value: ExpressionId,
    },
    Gravity,
    Offset(AxisParameters),
    /// Where its parameters are in [`CharacterStates`](crate::CharacterStates).
    HitDefinition(u32),
    /// Where its parameters are in [`CharacterStates`](crate::CharacterStates).
    ReversalDefinition(u32),
    HitBy(HitByParameters),
    HitOverride(HitOverrideParameters),
    HitVelocitySet(AxisParameters),
    HitFallVelocity,
    HitFallDamage,
    HitFallSet(HitFallSetParameters),
    AttackDistance {
        value: ExpressionId,
    },
    AttackMultiplierSet {
        value: ExpressionId,
    },
    DefenceMultiplierSet {
        value: ExpressionId,
    },
    LifeAdd(LifeAddParameters),
    LifeSet {
        value: ExpressionId,
    },
    MoveHitReset,
    HitAdd {
        value: ExpressionId,
    },
    TargetBind(BindParameters),
    BindToTarget(BindParameters),
    TargetState {
        value: ExpressionId,
        id: Option<ExpressionId>,
    },
    TargetLifeAdd {
        life: LifeAddParameters,
        id: Option<ExpressionId>,
    },
    TargetPowerAdd {
        value: ExpressionId,
        id: Option<ExpressionId>,
    },
    TargetFacing {
        value: ExpressionId,
        id: Option<ExpressionId>,
    },
    TargetVelocitySet {
        axes: AxisParameters,
        id: Option<ExpressionId>,
    },
    TargetVelocityAdd {
        axes: AxisParameters,
        id: Option<ExpressionId>,
    },
    TargetDrop(TargetDropParameters),
    /// Where its parameters are in [`CharacterStates`](crate::CharacterStates).
    Explod(u32),
    /// Where its parameters are in [`CharacterStates`](crate::CharacterStates).
    ModifyExplod(u32),
    RemoveExplod {
        id: Option<ExpressionId>,
    },
    ExplodBindTime {
        id: Option<ExpressionId>,
        time: Option<ExpressionId>,
    },
    /// `PalFX`. Where its parameters are in [`CharacterStates`](crate::CharacterStates).
    PaletteEffect(u32),
    /// `BGPalFX`: a palette effect on the stage. Its parameters are a `PalFX`'s.
    BackgroundPaletteEffect(u32),
    /// `AllPalFX`: a palette effect on everything shown. Its parameters are a `PalFX`'s.
    AllPaletteEffect(u32),
    /// `EnvColor`.
    EnvironmentColor(EnvironmentColorParameters),
    /// `Trans`.
    Trans(TransParameters),
    /// `AngleDraw`.
    AngleDraw(AngleDrawParameters),
    /// `AngleSet`, `AngleAdd` and `AngleMul`: the angle the player is drawn at, kept.
    AngleSet {
        value: Option<ExpressionId>,
    },
    AngleAdd {
        value: Option<ExpressionId>,
    },
    AngleMultiply {
        value: Option<ExpressionId>,
    },
    /// `VictoryQuote`: which of the character's quotes it says if it wins the match.
    VictoryQuote {
        value: Option<ExpressionId>,
    },
    /// Where its parameters are in [`CharacterStates`](crate::CharacterStates).
    AfterImage(u32),
    AfterImageTime {
        time: Option<ExpressionId>,
    },
    /// `EnvShake`.
    EnvironmentShake(ShakeParameters),
    /// `FallEnvShake`: the shake the last hit left for a fall.
    FallEnvironmentShake,
    MakeDust(DustParameters),
    /// `GameMakeAnim`: one of the fight's actions, shown by itself.
    GameMakeAnim(GameAnimationParameters),
    /// `RemapPal`.
    RemapPalette(PaletteRemapParameters),
    /// Where its parameters are in [`CharacterStates`](crate::CharacterStates).
    ForceFeedback(u32),
    /// Where its `HitDef` and its own parameters are in
    /// [`CharacterStates`](crate::CharacterStates).
    Projectile {
        hit_definition: u32,
        projectile: u32,
    },
    /// Where its parameters are in [`CharacterStates`](crate::CharacterStates).
    Helper(u32),
    DestroySelf(DestroySelfParameters),
    BindToParent(FamilyBindParameters),
    BindToRoot(FamilyBindParameters),
    /// `ParentVarSet`.
    ParentVariableSet(VariableWrite),
    /// `ParentVarAdd`.
    ParentVariableAdd(VariableWrite),
    /// `DisplayToClipboard`: where its parameters are in [`CharacterStates`](crate::CharacterStates).
    DisplayToClipboard(u32),
    /// `AppendToClipboard`: where its parameters are in [`CharacterStates`](crate::CharacterStates).
    AppendToClipboard(u32),
    ClearClipboard,
    Null,
}

impl ControllerKind {
    /// Whether firing it can make a hit on someone: start an attack, which takes life and
    /// puts whoever it meets in a state (`HitDef`), or one that answers an attack so
    /// (`ReversalDef`); send out something that hits (`Projectile`); or take life from, or
    /// put in a state, someone its player has hit (`TargetLifeAdd`, `TargetState`). Nothing
    /// else a controller does here reaches another player's life or state: an attack box by
    /// itself hits nothing, and a `Helper` makes a player whose own states say whether it
    /// can.
    pub fn can_hit(&self) -> bool {
        matches!(
            self,
            Self::HitDefinition(_)
                | Self::ReversalDefinition(_)
                | Self::Projectile { .. }
                | Self::TargetLifeAdd { .. }
                | Self::TargetState { .. }
        )
    }
}

/// `HitBy` and `NotHitBy`: one of the two slots of what can hit a player, for a while.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct HitByParameters {
    /// What can hit, already turned around for `NotHitBy`.
    pub attributes: mugen_expressions::HitAttributes,
    /// 0 for `value`, 1 for `value2`.
    pub slot: usize,
    pub time: Option<ExpressionId>,
}

/// `HitOverride`.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct HitOverrideParameters {
    pub attributes: mugen_expressions::HitAttributes,
    pub state: Option<ExpressionId>,
    pub slot: Option<ExpressionId>,
    pub time: Option<ExpressionId>,
    pub force_air: Option<ExpressionId>,
}

/// `HitFallSet`.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct HitFallSetParameters {
    pub value: Option<ExpressionId>,
    pub velocity_x: Option<ExpressionId>,
    pub velocity_y: Option<ExpressionId>,
}

/// `LifeAdd` and `TargetLifeAdd`.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LifeAddParameters {
    pub value: ExpressionId,
    pub kill: Option<ExpressionId>,
    pub absolute: Option<ExpressionId>,
}

/// `TargetBind` and `BindToTarget`.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BindParameters {
    pub time: Option<ExpressionId>,
    pub id: Option<ExpressionId>,
    pub position: [Option<ExpressionId>; 2],
    /// Where on the target `position` counts from: always its feet for `TargetBind`.
    pub point: BindPoint,
}

/// `BindToTarget`'s word after `pos`: where on the target it binds to, from the target's
/// `size.mid.pos` or `size.head.pos`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum BindPoint {
    #[default]
    Foot,
    Mid,
    Head,
}

impl BindPoint {
    /// Only the first letter is read.
    pub fn from_text(written: &str) -> Option<Self> {
        match written.trim().chars().next()?.to_ascii_lowercase() {
            'f' => Some(Self::Foot),
            'm' => Some(Self::Mid),
            'h' => Some(Self::Head),
            _ => None,
        }
    }
}

/// `TargetDrop`.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TargetDropParameters {
    pub exclude_id: Option<ExpressionId>,
    pub keep_one: Option<ExpressionId>,
}
