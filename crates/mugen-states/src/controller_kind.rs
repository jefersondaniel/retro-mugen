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
    /// # Reference
    ///
    /// - Names: `ChangeState`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Moves the player to another state of the states it runs. The controllers after it in
    /// the state don't run, and the new state runs at once, on the same tick. In a negative
    /// state (-1, -2 or -3), the rest of that state is skipped and the states after it still
    /// run.
    ///
    /// Like any change of state, it first turns a player (not a helper) that stands or crouches
    /// with control to face its opponent, when the stage turns players. The new state's
    /// `[Statedef]` then applies its own `anim` and `ctrl`, when it writes them, after these.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | The number of the state to go to. A negative number goes to state 0. | Required: without it the controller is left out |
    /// | `ctrl` | 0 takes control away from the player; a number above 0 gives it. A negative number leaves control as it is. | Control stays as it is |
    /// | `anim` | The action to play, from the player's own animations, even while it runs another character's states. -1, or an action the character doesn't have, keeps the one playing. | The action playing goes on |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 200, Back to standing]
    /// type = ChangeState
    /// trigger1 = AnimTime = 0
    /// value = 0
    /// ctrl = 1
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// These follow Ikemen-GO, where the M.U.G.E.N 1.1 documentation says nothing: a negative
    /// `value` goes to state 0, a negative `ctrl` leaves control as it is, and `anim = -1` keeps
    /// the action playing. A state number the character has no `[Statedef]` for is an empty
    /// state: the player does nothing there until something else changes its state.
    ChangeState(StateChange),
    /// # Reference
    ///
    /// - Names: `SelfState`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Moves the player to one of its own states. It works as
    /// [ChangeState](../changestate/) does, and also gives the player back its own states when
    /// a hit (`p2stateno` with `p2getp1state`) put it in the attacker's. A custom state ends
    /// with it: a thrown player uses it to get up in its own states.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | The number of the state to go to, in the player's own states. A negative number goes to state 0. | Required: without it the controller is left out |
    /// | `ctrl` | 0 takes control away from the player; a number above 0 gives it. A negative number leaves control as it is. | Control stays as it is |
    /// | `anim` | The action to play, from the player's own animations. -1, or an action the character doesn't have, keeps the one playing. | The action playing goes on |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 820, Back to my own states]
    /// type = SelfState
    /// trigger1 = AnimTime = 0
    /// value = 5050
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// As for `ChangeState`, these follow Ikemen-GO: a negative `value` goes to state 0, a
    /// negative `ctrl` leaves control as it is, and `anim = -1` keeps the action playing.
    SelfState(StateChange),
    /// # Reference
    ///
    /// - Names: `ChangeAnim`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Plays another action from the player's own animations. The action starts again even when
    /// it is the one playing.
    ///
    /// An action the character doesn't have changes nothing: the action playing goes on. While a
    /// hit has put the player in another character's states, it still plays its own actions:
    /// [ChangeAnim2](../changeanim2/) plays the other character's.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | The number of the action to play. A negative number plays action 0. | Required: without it the controller is left out |
    /// | `elem` | The element to start from, counting from 1. An element the action doesn't have, 0 and below too, starts it from its first. | 1: the first element |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 200, Recover]
    /// type = ChangeAnim
    /// trigger1 = AnimTime = 0
    /// value = 201
    /// ```
    ChangeAnimation(AnimationChange),
    /// # Reference
    ///
    /// - Names: `ChangeAnim2`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Plays another action from the animations of the character whose states the player runs.
    /// It is for throws: when a hit has put the opponent in the attacker's states (`p2stateno`),
    /// this plays an action of the attacker's, such as a being-thrown pose drawn for the
    /// opponent.
    ///
    /// In its own states, the player plays its own actions, as with
    /// [ChangeAnim](../changeanim/). An action the character doesn't have changes nothing, and
    /// the action starts again even when it is the one playing.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | The number of the action to play. A negative number plays action 0. | Required: without it the controller is left out |
    /// | `elem` | The element to start from, counting from 1. An element the action doesn't have, 0 and below too, starts it from its first. | 1: the first element |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 810, Thrown]
    /// type = ChangeAnim2
    /// trigger1 = Time = 0
    /// value = 810
    /// ```
    ChangeAnimation2(AnimationChange),
    /// # Reference
    ///
    /// - Names: `PlaySnd`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Plays a sound, from the character's own sounds or the fight's.
    ///
    /// A player has channels, from 0 to 31. A sound played on a channel stops the one playing
    /// there, unless `lowpriority` says otherwise. Channel 0 is for the voice: a hit stops what
    /// plays on it. The character's own sounds are also scaled by the `volumescale` in the
    /// `[Data]` section of its constants.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | The sound's group and number, as `2, 0`. An `F` before the group takes it from the fight's sounds (`F5, 2`); an `S`, or no letter, from the character's own. A group of -1, or a number below 0, plays nothing. | Required: without it the controller is left out |
    /// | `volumescale` | How loud it plays, in percent: 100 is as loud as the sound itself. | 100 |
    /// | `channel` | The player's channel it plays on, from 0 to 31. Another number plays it on no channel. | -1: no channel |
    /// | `lowpriority` | Not 0: a sound still playing on the channel goes on, and this one doesn't play. | 0 |
    /// | `freqmul` | What the sound's pitch is multiplied by: above 1 is higher, below 1 lower. | 1 |
    /// | `loop` | Not 0: the sound plays over and over until something stops it, as [StopSnd](../stopsnd/) does. | 0 |
    /// | `pan` | How far from the player the sound comes from, in the character's units: a positive value is in front of it, a negative one behind. | 0: from the player |
    /// | `abspan` | Like `pan`, but from the middle of the screen, a positive value to the right. Written with `pan`, it is the one used. | Not used |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 200, Shout]
    /// type = PlaySnd
    /// trigger1 = Time = 2
    /// value = 0, 1
    /// channel = 0
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// This follows Ikemen-GO: a sound played from the player, with `pan` or without, follows
    /// the player while it plays.
    PlaySound(PlaySoundParameters),
    /// `StopSnd`.
    ///
    /// # Reference
    ///
    /// - Names: `StopSnd`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Stops the sound playing on one of the player's channels, or every sound of the fight.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `channel` | The player's channel to stop, from 0 to 31. -1 stops every sound of the fight, other players' too. Any other number stops nothing. | Required: without it the controller is left out |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Quiet]
    /// type = StopSnd
    /// trigger1 = Time = 0
    /// channel = 0
    /// ```
    StopSound {
        channel: ExpressionId,
    },
    /// `SndPan`.
    ///
    /// # Reference
    ///
    /// - Names: `SndPan`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Moves the sound playing on one of the player's channels to a new place, left or right.
    /// Fired on every tick, it can move a sound across the screen.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `channel` | The player's channel, from 0 to 31. A number below 0 moves the sounds of every channel of the player. A number above 31 does nothing. | Required: without it the controller is left out |
    /// | `pan` | How far from the player the sound comes from, in the character's units: a positive value is in front of it, a negative one behind. | 0: from the player |
    /// | `abspan` | Like `pan`, but from the middle of the screen, a positive value to the right. Written with `pan`, it is the one used. | Not used |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Sound follows the dash]
    /// type = SndPan
    /// trigger1 = 1
    /// channel = 2
    /// pan = 0
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// The M.U.G.E.N 1.1 documentation asks for exactly one of `pan` and `abspan`. These follow
    /// Ikemen-GO: with neither, the sound moves to where the player is; with both, `abspan` is
    /// used.
    SoundPan(SoundPanParameters),
    /// # Reference
    ///
    /// - Names: `Pause`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Stops the fight for a number of ticks. Players stand still, unless `movetime` lets the
    /// one who made the pause move, and the stage stops unless `pausebg` says otherwise.
    ///
    /// The pause holds the fight from the next tick. A new `Pause` takes the place of one that
    /// is running. A `Pause` made during a [SuperPause](../superpause/) waits for it to end, and
    /// a `SuperPause` made during a `Pause` holds it: the `Pause` doesn't count down until the
    /// `SuperPause` ends.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `time` | How many ticks the pause lasts. 0 or less makes no pause. | 0: no pause |
    /// | `movetime` | How many ticks, from the start, the player who made the pause keeps moving. It can hit and be hit then. A value outside 0 to `time` counts as 0. | 0 |
    /// | `pausebg` | 1 stops the stage's background too; 0 lets it move. | 1 |
    /// | `endcmdbuftime` | How many ticks before the end the commands of players who can't move are kept, so a move pressed then comes out once the pause ends. A value outside 0 to `time` counts as 0. | 0 |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 3000, Freeze]
    /// type = Pause
    /// trigger1 = Time = 0
    /// time = 30
    /// movetime = 10
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// This follows Ikemen-GO: a `Pause` made while another one holds the fight gives a tick
    /// less of `movetime`.
    Pause(PauseParameters),
    /// # Reference
    ///
    /// - Names: `SuperPause`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Stops the fight for a dramatic moment, as a super move starts. The screen darkens, an
    /// animation and a sound can play, and the player can't be hit while it lasts.
    ///
    /// It works as [Pause](../pause/) does, and goes first: a `Pause` running when a
    /// `SuperPause` starts waits for it to end. A new `SuperPause` takes the place of one that is
    /// running. The animation shows at once; the pause holds the fight from the next tick.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `time` | How many ticks the pause lasts. 0 or less makes no pause. | 30 |
    /// | `movetime` | How many ticks, from the start, the player who made the pause keeps moving. A value outside 0 to `time` counts as 0. | 0 |
    /// | `pausebg` | 1 stops the stage's background too; 0 lets it move. | 1 |
    /// | `endcmdbuftime` | How many ticks before the end the commands of players who can't move are kept, so a move pressed then comes out once the pause ends. A value outside 0 to `time` counts as 0. | 0 |
    /// | `anim` | The action to show, from the fight's effects (`fightfx.air`). An `S` before the number takes it from the character's own animations (`S10`). A negative number shows nothing. | 100 |
    /// | `pos` | Where the animation shows, from the player's axis, in the character's units: x toward where the player faces, y down. | 0, 0 |
    /// | `sound` | The sound to play, as `10, 0`, from the fight's sounds. An `S` before the group takes it from the character's own (`S10, 0`). | No sound |
    /// | `darken` | 1 darkens the screen while the pause lasts; 0 doesn't. | 1 |
    /// | `p2defmul` | What the defence of the player's targets is multiplied by while they are being hit: above 1, they take less damage. 0 or less uses `Super.TargetDefenceMul` from the `[Rules]` of `mugen.cfg`; 1 changes nothing. | 0: the `mugen.cfg` value |
    /// | `poweradd` | Power added to the player, as [PowerAdd](../poweradd/) adds it. | 0 |
    /// | `unhittable` | 1: the player can't be hit while the pause lasts; 0: it can. | 1 |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 3000, Super start]
    /// type = SuperPause
    /// trigger1 = Time = 0
    /// time = 40
    /// anim = S3005
    /// sound = S20, 0
    /// poweradd = -1000
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// These follow Ikemen-GO: the default `anim` is 100, where the M.U.G.E.N 1.1 documentation
    /// says 30. A `movetime`, `pausebg` or `endcmdbuftime` that can't be read keeps its default,
    /// rather than leaving the controller out, as some characters write notes there.
    SuperPause(SuperPauseParameters),
    /// # Reference
    ///
    /// - Names: `PowerAdd`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Adds to the player's power, the bar that super moves spend. Power stays between 0 and the
    /// most the side can hold.
    ///
    /// Power belongs to the side: what a helper or a partner adds goes to the side's first
    /// player, and every player of the side reads it. Once the round is decided, power doesn't
    /// change.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | The power to add. A negative number takes power away. | Required: without it the controller is left out |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 3000, Spend a bar]
    /// type = PowerAdd
    /// trigger1 = Time = 0
    /// value = -1000
    /// ```
    PowerAdd {
        value: ExpressionId,
    },
    /// # Reference
    ///
    /// - Names: `PowerSet`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Sets the player's power, the bar that super moves spend. Power stays between 0 and the
    /// most the side can hold.
    ///
    /// As for [PowerAdd](../poweradd/), power belongs to the side, and doesn't change once the
    /// round is decided.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | The new power. | Required: without it the controller is left out |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -2, Keep power full]
    /// type = PowerSet
    /// trigger1 = Power < PowerMax
    /// value = PowerMax
    /// ```
    PowerSet {
        value: ExpressionId,
    },
    /// # Reference
    ///
    /// - Names: `CtrlSet`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Gives the player control, or takes it away. With control, the player's commands can start
    /// moves: walking, jumping, and the attacks its command file allows.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | 0 takes control away; any other number gives it. | Required: without it the controller is left out |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 200, Can act again]
    /// type = CtrlSet
    /// trigger1 = AnimElem = 4
    /// value = 1
    /// ```
    ControlSet {
        value: ExpressionId,
    },
    /// # Reference
    ///
    /// - Names: `VelSet`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Sets the player's velocity: how far it moves on each tick. A part that isn't written
    /// keeps its value. Velocities are in the character's own units, those of its `localcoord`.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `x` | The horizontal velocity, toward where the player faces: a positive value moves it forward, a negative one back. | Unchanged |
    /// | `y` | The vertical velocity: a negative value moves the player up, a positive one down. | Unchanged |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 40, Jump up]
    /// type = VelSet
    /// trigger1 = Time = 0
    /// x = 0
    /// y = -8.4
    /// ```
    VelocitySet(AxisParameters),
    /// # Reference
    ///
    /// - Names: `VelAdd`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Adds to the player's velocity: how far it moves on each tick. A part that isn't written
    /// stays as it is. Velocities are in the character's own units, those of its `localcoord`.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `x` | Added to the horizontal velocity, toward where the player faces: a positive value speeds it forward, a negative one back. | 0: unchanged |
    /// | `y` | Added to the vertical velocity: a positive value pulls the player down, a negative one up. | 0: unchanged |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1050, Fall faster]
    /// type = VelAdd
    /// trigger1 = 1
    /// y = 0.3
    /// ```
    VelocityAdd(AxisParameters),
    /// # Reference
    ///
    /// - Names: `VelMul`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Multiplies the player's velocity: how far it moves on each tick. A part that isn't
    /// written stays as it is. Fired on every tick with a number below 1, it slows the player
    /// down, as friction does.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `x` | What the horizontal velocity is multiplied by. | 1: unchanged |
    /// | `y` | What the vertical velocity is multiplied by. | 1: unchanged |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 100, Slow down]
    /// type = VelMul
    /// trigger1 = 1
    /// x = 0.85
    /// ```
    VelocityMultiply(AxisParameters),
    /// # Reference
    ///
    /// - Names: `PosSet`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Puts the player at a place on the stage, at once. A part that isn't written stays as it
    /// is. Positions are in the character's own units, those of its `localcoord`.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `x` | The horizontal position, from the middle of the screen: a positive value is to the right, whichever way the player faces. | Unchanged |
    /// | `y` | The vertical position, from the floor: a negative value is above it. | Unchanged |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 191, Back on the floor]
    /// type = PosSet
    /// trigger1 = Time = 0
    /// y = 0
    /// ```
    PositionSet(AxisParameters),
    /// # Reference
    ///
    /// - Names: `PosAdd`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Moves the player by a distance, at once, without changing its velocity. Distances are in
    /// the character's own units, those of its `localcoord`.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `x` | How far it moves toward where it faces: a negative value moves it back. | 0 |
    /// | `y` | How far it moves down: a negative value moves it up. | 0 |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Step in]
    /// type = PosAdd
    /// trigger1 = AnimElem = 2
    /// x = 15
    /// ```
    PositionAdd(AxisParameters),
    /// # Reference
    ///
    /// - Names: `PosFreeze`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Keeps the player from moving by its velocity on this tick. Its velocity stays as it is,
    /// and [PosSet](../posset/) and [PosAdd](../posadd/) still move it. It lasts one tick, so
    /// fire it on every tick the player should hold still.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | 0 lets the player move; any other number holds it. | 1 |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1100, Hang in the air]
    /// type = PosFreeze
    /// trigger1 = Time < 10
    /// ```
    PositionFreeze {
        value: Option<ExpressionId>,
    },
    /// # Reference
    ///
    /// - Names: `StateTypeSet`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Changes the player's state type, move type or physics, without changing its state. A part
    /// that isn't written stays as it is. A move that leaves the ground uses it to say the player
    /// is now in the air.
    ///
    /// Only the first letter of a value counts, in either case. A letter that isn't one of those
    /// below leaves the controller out.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `statetype` | `S` standing, `C` crouching, `A` in the air, `L` lying down. | Unchanged |
    /// | `value` | Read as `statetype` when that isn't written. | Not used |
    /// | `movetype` | `I` idle, `A` attacking, `H` being hit. | Unchanged |
    /// | `physics` | How the engine moves the player: `S` standing, `C` crouching, `A` in the air, `N` none. | Unchanged |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1200, Leave the ground]
    /// type = StateTypeSet
    /// trigger1 = AnimElem = 3
    /// statetype = A
    /// physics = A
    /// ```
    StateTypeSet(StateTypeChange),
    /// # Reference
    ///
    /// - Names: `Turn`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Turns the player to face the other way, at once. No turning animation plays.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1300, Cross over]
    /// type = Turn
    /// trigger1 = AnimElem = 5
    /// ```
    Turn,
    /// # Reference
    ///
    /// - Names: `VarSet`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Sets one of the player's variables: numbers it keeps for its own use, which triggers read
    /// as `Var(n)`, `FVar(n)`, `SysVar(n)` and `SysFVar(n)`.
    ///
    /// Name the variable in one of two ways: with `v` or `fv` and `value`, or in the key itself,
    /// as `var(3) = 10`. Only the key form writes system variables. A variable number out of
    /// range writes nothing. With `value` written, a variable named in a key is passed over.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `v` | The number of the int variable to set, 0 to 59. | Not used |
    /// | `fv` | The number of the float variable to set, 0 to 39. Written with `v`, it is the one used. | Not used |
    /// | `value` | The value to set. Set into an int variable, its fraction is cut off. | Required with `v` or `fv` |
    /// | `var(n)`, `fvar(n)`, `sysvar(n)`, `sysfvar(n)` | Sets that variable to the value written after `=`: `var` 0 to 59, `fvar` 0 to 39, `sysvar` and `sysfvar` 0 to 4. With more than one, the first is set. | Not used |
    ///
    /// With `value` but neither `v` nor `fv`, nothing is set. Without `value` or a variable
    /// named in a key, the controller is left out.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 200, Reset the counter]
    /// type = VarSet
    /// trigger1 = Time = 0
    /// var(3) = 0
    /// ```
    VariableSet(VariableWrite),
    /// # Reference
    ///
    /// - Names: `VarAdd`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Adds to one of the player's variables: numbers it keeps for its own use, which triggers
    /// read as `Var(n)`, `FVar(n)`, `SysVar(n)` and `SysFVar(n)`.
    ///
    /// The variable is named as for [VarSet](../varset/): with `v` or `fv` and `value`, or in the
    /// key itself, as `var(3) = 1`. Only the key form adds to system variables. A variable number
    /// out of range changes nothing. With `value` written, a variable named in a key is passed
    /// over.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `v` | The number of the int variable to add to, 0 to 59. | Not used |
    /// | `fv` | The number of the float variable to add to, 0 to 39. Written with `v`, it is the one used. | Not used |
    /// | `value` | What to add. Added to an int variable, its fraction is cut off. | Required with `v` or `fv` |
    /// | `var(n)`, `fvar(n)`, `sysvar(n)`, `sysfvar(n)` | Adds the value written after `=` to that variable: `var` 0 to 59, `fvar` 0 to 39, `sysvar` and `sysfvar` 0 to 4. With more than one, the first is used. | Not used |
    ///
    /// With `value` but neither `v` nor `fv`, nothing changes. Without `value` or a variable
    /// named in a key, the controller is left out.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 200, Count the hits]
    /// type = VarAdd
    /// trigger1 = MoveHit = 1
    /// var(3) = 1
    /// ```
    VariableAdd(VariableWrite),
    /// # Reference
    ///
    /// - Names: `VarRandom`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Sets an int variable to a random whole number from a range, both ends included. Float
    /// variables can't be set this way.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `v` | The number of the int variable to set, 0 to 59. Another number sets nothing. | Required: without it the controller is left out |
    /// | `range` | The least and the greatest value, as `1, 3`. One number alone is the greatest, from 0. The two the other way round are swapped. | 0, 1000 |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 195, Pick a taunt]
    /// type = VarRandom
    /// trigger1 = Time = 0
    /// v = 10
    /// range = 1, 3
    /// ```
    VariableRandom {
        index: ExpressionId,
        range_low: Option<ExpressionId>,
        range_high: Option<ExpressionId>,
    },
    /// # Reference
    ///
    /// - Names: `VarRangeSet`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Sets a run of int variables, or of float variables, all to the same value. System
    /// variables are left alone.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | The value for the int variables. | Required: `value` or `fvalue`; with neither the controller is left out |
    /// | `fvalue` | The value for the float variables, when `value` isn't written. | Not used |
    /// | `first` | The number of the first variable to set. Below 0, or past `last`, nothing is set. | 0 |
    /// | `last` | The number of the last variable to set. Past the last variable there is, it stops there. | 59 for int variables, 39 for float variables |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 5900, Clear the variables]
    /// type = VarRangeSet
    /// trigger1 = RoundNo = 1
    /// value = 0
    /// ```
    VariableRangeSet(VariableRangeWrite),
    /// # Reference
    ///
    /// - Names: `Width`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Widens the player for one tick: how close it gets to the screen's edges, and to other
    /// players. It lasts one tick, so fire it on every tick it should hold.
    ///
    /// The edge width keeps the player that far in from the edges of the screen. The player
    /// width is added to the width in its constants (`ground.front`, `ground.back`, `air.front`,
    /// `air.back`) when players push each other. Widths are in the character's own units. Each
    /// time it runs, it sets all four widths, 0 for any it isn't given.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `edge` | The edge width in front of the player, then behind it. | 0, 0 |
    /// | `player` | The player width in front of the player, then behind it. | 0, 0 |
    /// | `value` | Both widths at once, in front then behind, when neither `edge` nor `player` is written. | Not used |
    ///
    /// With none of the three, the controller is left out.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1400, Wide stance]
    /// type = Width
    /// trigger1 = 1
    /// player = 20, 10
    /// ```
    Width(WidthParameters),
    /// # Reference
    ///
    /// - Names: `SprPriority`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Sets the player's sprite priority: when players overlap, the one with the higher number
    /// is drawn in front.
    ///
    /// It stays until something changes it: another `SprPriority`, a state's `sprpriority`, or
    /// a hit's `p1sprpriority` and `p2sprpriority`.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | The priority. Characters use -5 to 5. | 0 |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, In front]
    /// type = SprPriority
    /// trigger1 = Time = 0
    /// value = 2
    /// ```
    SpritePriority {
        value: Option<ExpressionId>,
    },
    /// # Reference
    ///
    /// - Names: `AssertSpecial`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Turns on up to three special flags, such as `invisible` or `nowalk`. A flag lasts the tick
    /// it is asserted on, so assert it on every tick it should hold.
    ///
    /// Following Ikemen-GO, `timerfreeze` and `nokoslow` asserted while a pause holds the fight
    /// stay on until the pause ends.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `flag` | The name of a flag, in any case. | Required: without it the controller is left out |
    /// | `flag2` | A second flag. | None |
    /// | `flag3` | A third flag. | None |
    ///
    /// A name that isn't one of the flags below, or a flag key written blank, leaves the
    /// controller out.
    ///
    /// ## Flags
    ///
    /// | Flag | What it does |
    /// |---|---|
    /// | `intro` | The character is playing its intro: the round doesn't start while any character asserts it. |
    /// | `invisible` | The player isn't drawn, nor are its shadow and reflection. Its afterimages still show. |
    /// | `roundnotover` | The character is playing its win pose: the round doesn't end while it is asserted, unless a button skips the win poses. |
    /// | `nobardisplay` | Hides the life and power bars and the rest of the fight screen. |
    /// | `nobg` | Hides the stage's background. |
    /// | `nofg` | Hides the stage's foreground. |
    /// | `nostandguard` | The player can't guard standing. |
    /// | `nocrouchguard` | The player can't guard crouching. |
    /// | `noairguard` | The player can't guard in the air. |
    /// | `noautoturn` | The player doesn't turn by itself to face its opponent. |
    /// | `nojugglecheck` | The player's hits don't count juggle points: they hit an opponent in the air whatever its juggle points. |
    /// | `noko` | Nobody is knocked out: a player whose life runs out stays in the fight. An Ikemen-GO extra. |
    /// | `nokosnd` | A player knocked out while it is asserted makes no knockout sound (sound 11, 0). |
    /// | `nokoslow` | The end of the round isn't shown in slow motion. |
    /// | `noshadow` | The player casts no shadow or reflection. |
    /// | `globalnoshadow` | No shadows or reflections show: of players, projectiles and explods. |
    /// | `nomusic` | The music pauses, and goes on from where it was. |
    /// | `nowalk` | The player can't go into its walk states, even with control. |
    /// | `timerfreeze` | The round's timer doesn't count down. |
    /// | `unguardable` | The player's hits can't be guarded. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 191, Intro]
    /// type = AssertSpecial
    /// trigger1 = 1
    /// flag = intro
    /// flag2 = nobardisplay
    /// ```
    AssertSpecial(Assertions),
    /// # Reference
    ///
    /// - Names: `ScreenBound`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Sets, for one tick, whether the player stays on the screen and whether the camera
    /// follows it. Fire it on every tick it should hold.
    ///
    /// When it runs, all it doesn't turn on is off: written with no parameters, it lets the
    /// player leave the screen, and the camera doesn't follow it. Without it, a player, or a
    /// helper with `helpertype = player`, stays on the screen and is followed; a normal helper is
    /// neither.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | 1 keeps the player within the screen and the stage's bounds; 0 lets it leave them. | 0 |
    /// | `movecamera` | Two flags, for x then y: 1 makes the camera follow the player along that axis. | 0, 0 |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1500, Fly off the screen]
    /// type = ScreenBound
    /// trigger1 = 1
    /// value = 0
    /// movecamera = 0, 0
    /// ```
    ScreenBound(ScreenBoundParameters),
    /// # Reference
    ///
    /// - Names: `Zoom`
    /// - Origin: Ikemen-GO
    /// - Support: partial
    ///
    /// Shows a close-up of the fight for the tick it fires on. Fire it on every tick the
    /// close-up should last; once it stops, the view goes back to the camera's at once.
    ///
    /// The close-up stays within what the camera shows and within the stage's bounds. Ikemen-GO's
    /// `endlag`, `time`, `camerabound` and `stagebound` aren't read: written, they do nothing.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `pos` | Where the view moves, from where the camera looks, in the character's units: x to the right, y down. | 0, 0 |
    /// | `scale` | How much closer the view is: 2 shows things twice as big. 1 or less shows what the camera shows; 0 or less counts as 1. | 1 |
    /// | `lag` | How slowly the view moves to what the zoom asks for, from 0, at once, toward 1, slower. A value outside 0 to 1 counts as 0. | 0 |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 3000, Close-up]
    /// type = Zoom
    /// trigger1 = Time < 60
    /// scale = 1.5
    /// lag = 0.2
    /// ```
    Zoom(ZoomParameters),
    /// # Reference
    ///
    /// - Names: `PlayerPush`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Sets, for one tick, whether the player pushes other players away when their bodies
    /// overlap. Turned off, players pass through each other, but can still hit and be hit.
    ///
    /// Without it, players push each other from the intro to the end of the round, and a normal
    /// helper doesn't push.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | 0 turns pushing off for this tick; any other number turns it on. | Required: without it the controller is left out |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 700, Roll through]
    /// type = PlayerPush
    /// trigger1 = 1
    /// value = 0
    /// ```
    PlayerPush {
        value: ExpressionId,
    },
    /// # Reference
    ///
    /// - Names: `Gravity`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Pulls the player down: adds the `yaccel` of the `[Movement]` section of its constants to
    /// its vertical velocity. Fire it on every tick the player should fall.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1050, Fall]
    /// type = Gravity
    /// trigger1 = 1
    /// ```
    Gravity,
    /// # Reference
    ///
    /// - Names: `Offset`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Draws the player away from where it is, for one tick. Its collision boxes move with the
    /// picture; its position doesn't change. Offsets are in the character's own units, and the
    /// `draw.offset` of its constants is added to them.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `x` | How far right on the screen the player is drawn, whichever way it faces. | 0 |
    /// | `y` | How far down the player is drawn: a negative value draws it higher. | 0 |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 5000, Shake when hit]
    /// type = Offset
    /// trigger1 = Time % 2 = 0
    /// x = 2
    /// ```
    Offset(AxisParameters),
    /// Where its parameters are in [`CharacterStates`](crate::CharacterStates).
    ///
    /// # Reference
    ///
    /// - Names: `HitDef`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Starts an attack. From now on, the player's attack boxes (`Clsn1`) hit, once each, the
    /// players they touch that the attack can reach, until the player enters a state without
    /// `hitdefpersist` or another `HitDef` replaces it. Each time it fires is a new attack, which
    /// can hit again whom the last one hit. Its parameters say what the attack is, what it does
    /// to the player it hits (the target) and to the attacker, and how it can be guarded.
    ///
    /// Every number is an expression, worked out when the controller fires. Words (`attr`, the
    /// flags, the types) are read when the character loads. A parameter written blank counts as
    /// not written, but for `hitflag` and the words in the first table. Lengths and velocities
    /// are in the character's own units.
    ///
    /// ## Parameters
    ///
    /// ### What the attack is
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `attr` | What the attack is, matched by `HitBy`, `NotHitBy`, `HitOverride` and `ReversalDef`: the state it is made in (`S`, `C` or `A`), then its kinds, each a class (`N` normal, `S` special, `H` hyper) and a type (`A` attack, `T` throw, `P` projectile), as in `S, NA`. | None: the attack can hit nobody |
    /// | `hitflag` | Which targets it can hit: `H` standing, `L` crouching, `M` both, `A` in the air, `F` falling, `D` lying down. `-` hits only a target that isn't being hit, `+` only one being hit and not guarding, and `P` also hits projectiles. Written blank, it hits nobody. | `MAF` |
    /// | `guardflag` | Which targets can guard it: `H`, `L`, `M` and `A`, as in `hitflag`. A target lying down never guards. | None: it can't be guarded |
    /// | `affectteam` | Whose players it hits: `E` enemies, `F` friends, `B` both. | `E` |
    /// | `priority` | Which of two attacks that meet on the same tick lands: the higher number wins. A second value, `Hit`, `Miss` or `Dodge`, says what happens when both are equal: `Hit` lands against `Hit` and `Miss`, and nothing else lands. | `4, Hit` |
    /// | `animtype` | How the target's hit animation looks: `Light`, `Medium`, `Hard`, `Back`, `Up` or `DiagUp`. On the ground, `Back`, `Up` and `DiagUp` show as `Hard` when the hit doesn't lift the target. | `Light` |
    /// | `air.animtype` | The same, for a target hit in the air. | `animtype` |
    /// | `fall.animtype` | The same, for a target the hit makes fall. | `Up` or `DiagUp` when `air.animtype` is one, else `Back` |
    /// | `ground.type` | Where the hit lands on a target on the ground: `High`, `Low`, `Trip` (to the trip state, 5070) or `None` (no hit state, pause, power or combo hit). A hit from behind swaps `High` and `Low`. | `High` |
    /// | `air.type` | The same, for a target in the air. | `ground.type` |
    ///
    /// The words of `affectteam`, `animtype`, `air.animtype`, `fall.animtype`, `ground.type` and
    /// `air.type` are read by their first letter. Written blank, or with a letter none of them
    /// starts with, they leave the controller out.
    ///
    /// ### Damage, pauses, sparks and sounds
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `damage` | The life the hit takes, then the life a guarded hit takes. Both are scaled by the attacker's attack and the target's defence, rounded once; a hit that takes any takes at least 1. A negative value gives life. | `0, 0` |
    /// | `kill` | 0 leaves the target at least 1 life on a hit. | `1` |
    /// | `guard.kill` | 0 leaves it at least 1 life on a guard. With 1, a guard that would take its last life is a hit instead. | `1` |
    /// | `pausetime` | The ticks the attacker stops, then the ticks the target shakes, on a hit. | `0, 0` |
    /// | `guard.pausetime` | The same, on a guard. | `pausetime` |
    /// | `sparkno` | The spark shown on a hit: an action of the fight's `fightfx`, or of the character's own animations with an `S` before it, as in `S7000`. -1 shows none. | The character's `[Data] sparkno` |
    /// | `guard.sparkno` | The spark shown on a guard. | The character's `[Data] guard.sparkno` |
    /// | `sparkxy` | Where the spark shows: x from the target's front edge (negative is inside it), y from the attacker. | `0, 0` |
    /// | `hitsound` | The sound played on a hit, as `group, number`: one of the fight's sounds, or of the character's own with an `S` before the group. | None |
    /// | `guardsound` | The sound played on a guard. | None |
    /// | `p1sprpriority` | The attacker's sprite priority once the hit lands (not a projectile's owner). `sprpriority` is read when it isn't written. | `1` |
    /// | `p2sprpriority` | The target's sprite priority once the hit lands. | `0` |
    ///
    /// ### Where each player goes
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `p1stateno` | The state the attacker goes to when the hit lands, without control. | None |
    /// | `p2stateno` | The state the target goes to, being hit and without control. | None |
    /// | `p2getp1state` | 1 puts the target in the attacker's states for `p2stateno`, 0 in its own. | `1` with `p2stateno`, else `0` |
    /// | `p1facing` | -1 turns the attacker around when the hit lands. | `0`: no turn |
    /// | `p1getp2facing` | 1 turns the attacker to face the way the target faces, -1 the other way. It wins over `p1facing`. | `0` |
    /// | `p2facing` | 1 turns the target toward the attacker, -1 away from it. | `0` |
    /// | `forcestand` | 1 puts a crouching target in the standing hit states. | `1` when `ground.velocity` has a y other than 0, else `0` |
    /// | `mindist` | The nearest the target can be to the attacker after the hit, as `x, y`, x toward where the attacker faces. A target nearer is moved out to it. | No limit |
    /// | `maxdist` | The farthest the target can be; a target farther is moved in. | No limit |
    /// | `snap` | Moves the target to this place from the attacker, as `x, y, time`. The time is how long the attacker holds it there: 0 not at all, a negative one as long as it is being hit. | None |
    ///
    /// ### How long the target is stunned and how it moves
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `ground.hittime` | The ticks a target hit on the ground stays stunned. A ground hit that lifts it uses `air.hittime`. | `0` |
    /// | `ground.slidetime` | The ticks a target hit on the ground slides back. | `0` |
    /// | `guard.hittime` | The ticks a guarding target stays stunned. | `ground.hittime` |
    /// | `guard.slidetime` | The ticks a guarding target slides back. | `ground.slidetime` |
    /// | `guard.ctrltime` | The ticks before a target guarding on the ground gets control back. | `guard.slidetime` |
    /// | `airguard.ctrltime` | The same, for a guard in the air. | `guard.ctrltime` |
    /// | `air.hittime` | The ticks a target hit in the air stays stunned, if it doesn't fall. | `20` |
    /// | `down.hittime` | The same, for a target hit while lying down. | `20` |
    /// | `guard.dist` | How near an opponent has to be to start guarding against this attack. | The character's `[Size] attack.dist` |
    /// | `yaccel` | How fast the target falls while it is being hit. | `0.35` in a game 320 wide, scaled to the game's width |
    /// | `ground.velocity` | The velocity a target hit on the ground gets, as `x, y`; a negative x moves it away from the attacker. | `0, 0` |
    /// | `air.velocity` | The velocity a target hit in the air gets. | `0, 0` |
    /// | `down.velocity` | The velocity a target hit while lying down gets. | `air.velocity` |
    /// | `guard.velocity` | The velocity away from the attacker a target guarding on the ground gets: x only. | The x of `ground.velocity` |
    /// | `airguard.velocity` | The velocity a target guarding in the air gets, as `x, y`. | `air.velocity`, x times 1.5 and y times 0.5 |
    /// | `ground.cornerpush.veloff` | How fast the attacker is pushed back when it hits a target in a corner on the ground. | 1.3 times `guard.velocity`, or 0 for an attack made in the air |
    /// | `air.cornerpush.veloff`, `down.cornerpush.veloff`, `guard.cornerpush.veloff`, `airguard.cornerpush.veloff` | The same, for a hit in the air, on a target lying down, and a guard on the ground and in the air. | `ground.cornerpush.veloff` |
    /// | `air.juggle` | Read and ignored: the juggle points an attack costs are its state's `juggle`. | — |
    ///
    /// ### Falls
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `fall` | 1 makes a target hit on the ground, or lying down, fall. | `0` |
    /// | `air.fall` | 1 makes a target hit in the air fall. | `fall` |
    /// | `forcenofall` | 1 ends a fall an earlier hit started. | `0` |
    /// | `fall.xvelocity` | The x velocity of the target's bounce when it reaches the ground. | The velocity it has |
    /// | `fall.yvelocity` | The y velocity of the bounce. | `-4.5` in a game 320 wide, scaled to the game's width |
    /// | `fall.recover` | 0 stops the target from recovering from the fall. | `1` |
    /// | `fall.recovertime` | The ticks of falling before the target can recover. | `4` |
    /// | `fall.damage` | The life the target loses when it reaches the ground, through `HitFallDamage`. | `0` |
    /// | `fall.kill` | 0 leaves the target at least 1 life from `fall.damage`. | `1` |
    /// | `down.bounce` | 1 makes a target lying down that the hit lifts bounce when it lands. | `0` |
    ///
    /// ### Hits, chains and power
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `id` | The hit's number, for `chainID`, `nochainID` and the controllers that name targets. A negative one is 0. | `0` |
    /// | `chainID` | The hit lands only on a target whose last hit had this `id`. | -1: any target |
    /// | `nochainID` | Up to two `id`s: the hit doesn't land on a target whose last hit from this attacker had one. | None |
    /// | `hitonce` | 1 hits one target only: once it lands or is guarded, the attacker drops its other targets. | `1` for a throw (a `T` in `attr`), else `0` |
    /// | `numhits` | How many hits it adds to the combo counter and the target's hit count. | `1` |
    /// | `getpower` | The power the attacker gets on a hit, then on a guard. | 0.7 for each point of damage, and half that on a guard |
    /// | `givepower` | The power the target gets on a hit, then on a guard. | 0.6 for each point of damage, and half that on a guard |
    ///
    /// ### Screen shake and colours
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `envshake.time` | The ticks the screen shakes when the hit lands. | `0`: no shake |
    /// | `envshake.freq` | How fast it shakes. | `60` |
    /// | `envshake.ampl` | How far it shakes. | `-4` |
    /// | `envshake.phase` | Where in its swing it starts. | `90` when `envshake.freq` is 90 or more, else `0` |
    /// | `fall.envshake.time`, `.freq`, `.ampl`, `.phase` | The shake when the target reaches the ground from the fall, through `FallEnvShake`. | As `envshake` |
    /// | `palfx.time` | The ticks the target's colours change for. Only a time above 0 changes them. | `0` |
    /// | `palfx.add` | Added to the target's red, green and blue. | `0, 0, 0` |
    /// | `palfx.mul` | What red, green and blue are multiplied by, 256 for no change. | `256, 256, 256` |
    /// | `palfx.sinadd` | Added to red, green and blue along a wave, as `r, g, b, period`. | `0, 0, 0, 0` |
    /// | `palfx.invertall` | 1 inverts the colours. | `0` |
    /// | `palfx.color` | How much colour is left, from 0 (grey) to 256 (all). | `256` |
    ///
    /// A `HitDef` is left out, and the rest of the character still loads, when `attr` has a
    /// state letter other than `S`, `C` or `A`, when `priority` has a class other than `Hit`,
    /// `Miss` or `Dodge`, or a comma with no number before it, or when a value isn't an
    /// expression that reads.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 200, Light punch]
    /// type = HitDef
    /// trigger1 = Time = 0
    /// attr = S, NA
    /// damage = 23, 0
    /// animtype = Light
    /// guardflag = MA
    /// hitflag = MAF
    /// priority = 3, Hit
    /// pausetime = 8, 8
    /// sparkno = 0
    /// sparkxy = -10, -76
    /// hitsound = 5, 0
    /// guardsound = 6, 0
    /// ground.type = High
    /// ground.slidetime = 5
    /// ground.hittime = 11
    /// ground.velocity = -4
    /// air.velocity = -1.5, -3
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// - `attr` isn't required: without it the attack hits nobody. `hitflag` written blank hits
    ///   nobody too, and its `P` letter comes from Ikemen-GO.
    /// - `guard.slidetime` defaults to `ground.slidetime`, as character authors expect, where the
    ///   documentation says `guard.hittime`.
    /// - `air.juggle` does nothing in a player's `HitDef`, as in Ikemen-GO: the state's `juggle`
    ///   is what an attack costs. A `Projectile`'s `air.juggle` counts.
    /// - `chainID` looks at the last hit the target took from anyone, the attacker's partner or
    ///   helpers too, as in Ikemen-GO.
    /// - `snap` takes a third value, how long the attacker holds the target, from Ikemen-GO.
    /// - The power `getpower` and `givepower` give by default is 0.7 and 0.6 of the damage,
    ///   the values `mugen.cfg` ships with; a game's own `mugen.cfg` doesn't change them.
    /// - `palfx.time = -1` changes nothing here, as in Ikemen-GO.
    /// - A `ground.type = None` hit gives no pause, power or combo hit, as in Ikemen-GO.
    /// - A `HitDef` that doesn't read is left out with a warning, and the character still loads;
    ///   Ikemen-GO refuses the character.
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
