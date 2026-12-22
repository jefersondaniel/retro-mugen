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
    /// | `value` | The sound's group and number, as `2, 0`. An `F` before the group takes it from the fight's sounds (`F5, 2`); an `S`, or no letter, from the character's own. A negative group, or a number below 0, plays nothing. | Required: without it the controller is left out |
    /// | `volumescale` | How loud it plays, in percent: 100 is as loud as the sound itself. | 100 |
    /// | `channel` | The player's channel it plays on, from 0 to 31. Another number plays it on no channel. | -1: no channel |
    /// | `lowpriority` | Not 0: a sound still playing on the channel goes on, and this one doesn't play. | 0 |
    /// | `freqmul` | What the sound's pitch is multiplied by: above 1 is higher, below 1 lower. | 1 |
    /// | `loop` | Not 0: the sound plays over and over until something stops it, as [StopSnd](../stopsnd/) does. | 0 |
    /// | `pan` | How far from the player the sound comes from, in the character's units: a positive value is in front of it, a negative one behind. | 0: from the player |
    /// | `abspan` | How far from the middle of the screen the sound comes from, in the game's own pixels (`GameWidth` in `mugen.cfg` is the screen's whole width), not the character's units: a positive value is to the right, a negative one to the left. Written with `pan`, it is the one used. | Not used |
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
    /// | `abspan` | How far from the middle of the screen the sound comes from, in the game's own pixels (`GameWidth` in `mugen.cfg` is the screen's whole width), not the character's units: a positive value is to the right, a negative one to the left. Written with `pan`, it is the one used. | Not used |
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
    /// | `p2defmul` | What the defence of every player on another side that is being hit, guarding included, is multiplied by while it stays being hit: above 1, they take less damage. 0 or less uses `Super.TargetDefenceMul` from the `[Rules]` of `mugen.cfg`; 1 changes nothing. | 0: the `mugen.cfg` value |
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
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// These follow Ikemen-GO, where the documentation allows one variable: with `value`, `fv`
    /// is the one set when both `v` and `fv` are written; without `value`, the first `var(…)` or
    /// `fvar(…)` key is.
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
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// These follow Ikemen-GO, where the documentation allows one variable: with `value`, `fv`
    /// is the one added to when both `v` and `fv` are written; without `value`, the first
    /// `var(…)` or `fvar(…)` key is.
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
    /// | `fall.envshake.time`, `.freq`, `.ampl`, `.phase` | The shake when the target reaches the ground from the fall, through `FallEnvShake`. | Their own, whatever `envshake` says: `0` (no shake), `60`, `-4`, and `90` when `fall.envshake.freq` is 90 or more, else `0` |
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
    /// - The shake `envshake` makes fades out over its time, as in Ikemen-GO; an
    ///   [EnvShake](../envshake/) keeps its size to the end.
    HitDefinition(u32),
    /// Where its parameters are in [`CharacterStates`](crate::CharacterStates).
    ///
    /// # Reference
    ///
    /// - Names: `ReversalDef`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Gets the player ready to reverse attacks: to stop an opponent's attack and answer it.
    ///
    /// A reversal happens when one of the player's attack boxes (`Clsn1`) touches an attack box
    /// of an opponent whose `HitDef` can still hit, and that attack is of a kind `reversal.attr`
    /// names. The attack's state letter is the state its player is in now. The reversed attack
    /// hits no more, and `MoveReversed` turns true for its player. The player who reverses gets
    /// `MoveHit`, the reversed player as a target, and goes to `p1stateno` when it has one. A
    /// reversal takes no life: the attack in `p1stateno` does that. Projectiles can't be
    /// reversed, and reversals land before the tick's hits.
    ///
    /// It stays ready as a [HitDef](../hitdef/) does: until the player enters a state without
    /// `hitdefpersist`, another `HitDef` or `ReversalDef` replaces it, or, with `hitonce`, it has
    /// reversed once. A player can't attack and reverse at once. Each opponent is reversed once.
    /// A `ReversalDef` with `reversal.attr` written blank reverses nothing: write one to stop a
    /// reversal early.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `reversal.attr` | The attacks it reverses, written as a `HitDef`'s `attr`: the states, then the kinds, as in `SA, NA, SA`. Written blank, it reverses nothing. | Required: without it the controller is left out |
    /// | `attr` | What the reversal itself is, as a `HitDef`'s `attr`. A `HitOverride` of the reversed player that matches it stops a reversal with `p1stateno` or `p2stateno`. | None |
    /// | `pausetime` | The ticks the player stops, then the ticks the reversed player shakes. The reversed player can't be hit for the first number of ticks, and one more. | `0, 0` |
    /// | `sparkno` | The spark shown, as in a `HitDef`. -1 shows none. | The character's `[Data] sparkno` |
    /// | `sparkxy` | Where the spark shows: x from the player, toward where it faces; y added to the `sparkxy` of the reversed attack, from the reversed player. | `0, 0` |
    /// | `hitsound` | The sound played, as in a `HitDef`. | None |
    /// | `p1stateno` | The state the player goes to when it reverses, without control. | None |
    /// | `p2stateno` | The state the reversed player goes to, being hit and without control. | None |
    /// | `p2getp1state` | 1 puts the reversed player in the player's states for `p2stateno`, 0 in its own. | `1` with `p2stateno`, else `0` |
    /// | `p1sprpriority` | The player's sprite priority once it reverses. | `1` |
    /// | `p2sprpriority` | The reversed player's sprite priority. | `0` |
    ///
    /// These `HitDef` parameters count too, as they do there: `affectteam` (whose attacks it
    /// reverses), `hitonce`, `id`, `numhits`, the first value of `getpower`, `p2facing`,
    /// `ground.type` and `air.type` (with `None`, the player doesn't stop and no hit is counted),
    /// the fall parameters (`fall`, `air.fall`, `forcenofall`, `fall.xvelocity`,
    /// `fall.yvelocity`, `fall.recover`, `fall.recovertime`, `fall.damage`, `fall.kill` and
    /// `fall.envshake`), `palfx` and `envshake`. The others, `damage` among them, do nothing here.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1300, Reversal]
    /// type = ReversalDef
    /// trigger1 = Time = 0
    /// reversal.attr = SA, AA
    /// pausetime = 0, 0
    /// sparkno = 40
    /// sparkxy = 40, 0
    /// hitsound = 6, 0
    /// p1stateno = 1310
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// - More `HitDef` parameters count than the five the documentation names, as in Ikemen-GO.
    /// - Only the y of `sparkxy` is added to the reversed attack's; its x is from the player, as
    ///   in Ikemen-GO.
    ReversalDefinition(u32),
    /// # Reference
    ///
    /// - Names: `HitBy`, `NotHitBy`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Says which attacks can hit the player, for a while. `HitBy` lets only the attacks it names
    /// hit; `NotHitBy` lets every attack hit but those it names.
    ///
    /// The player has two slots for this, set with `value` or `value2`. Each controller sets one
    /// slot and replaces what it held. An attack hits only if it fits every slot that is on: its
    /// state letter must be in the slot, and so must one of its kinds. The state letter is the
    /// state the attacker is in now, or for a projectile the one written in its `attr`. A slot
    /// that is off lets everything through.
    ///
    /// `NotHitBy` fills its slot with every state and every kind it doesn't name, the states and
    /// the kinds each on their own. So `NotHitBy` with `value = S, NA` stops every attack made
    /// standing and every normal attack, not only standing normal attacks.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | The attacks the first slot names, written as a `HitDef`'s `attr`: the states, then the kinds, as in `SCA, NA, SA`. Written blank, `HitBy` lets nothing hit and `NotHitBy` lets everything hit. | Required, or `value2`: without either the controller is left out |
    /// | `value2` | The same, for the second slot. Read only when `value` isn't written. | None |
    /// | `time` | The ticks the slot stays on. A negative time keeps it on until another `HitBy` or `NotHitBy` sets that slot. | `1` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1310, Invincible]
    /// type = NotHitBy
    /// trigger1 = Time = 0
    /// value = SCA
    /// time = 10
    /// ```
    HitBy(HitByParameters),
    /// # Reference
    ///
    /// - Names: `HitOverride`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Sends the player to a state of its own when an attack of a given kind hits it, in place of
    /// its usual hit states.
    ///
    /// The player has 8 override slots. When an attack hits it and fits an override that is on
    /// (the attack's state letter, the state its attacker is in now, and one of its kinds are in
    /// `attr`), the player takes the hit's damage and what the hit sets for `GetHitVar`, then
    /// goes to `stateno` in its own states. It doesn't guard such a hit, and the attacker doesn't
    /// get it as a target, so target controllers don't reach it. An attack with `p1stateno` or
    /// `p2stateno`, as a throw has, misses a player with an override it fits; so does a
    /// `ReversalDef` with either.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `attr` | The attacks it takes, written as a `HitDef`'s `attr`: the states, then the kinds, as in `SA, AP`. Written blank, it takes none. | None: it takes no attack |
    /// | `stateno` | The state the player goes to, in its own states. Without it, or with a negative number, the player goes to its usual hit state, but the override still takes the hit. | None |
    /// | `slot` | Which of the 8 slots, 0 to 7, it goes in, in place of what that slot held. A number out of range is 0. | `0` |
    /// | `time` | The ticks it stays on, counted only out of the player's hit pause. -1 keeps it on until another override takes its slot. 0, or a number below -1, is one tick. | `1` |
    /// | `forceair` | 1 takes the hit as if the player were in the air: the hit's `air.` values apply. | `0` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1300, Counter projectiles]
    /// type = HitOverride
    /// trigger1 = Time = 0
    /// attr = SA, AP
    /// stateno = 1310
    /// time = 8
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// - `attr` and `stateno` aren't required. Without `stateno`, or with a negative one, the
    ///   player goes to its usual hit state, as in Ikemen-GO.
    /// - A `time` of 0, or below -1, lasts a tick, as in Ikemen-GO.
    /// - An attack with `p2stateno` misses a player with an override it fits whatever its
    ///   `p2getp1state`, where the documentation names `p2getp1state = 1`.
    HitOverride(HitOverrideParameters),
    /// # Reference
    ///
    /// - Names: `HitVelSet`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Sets the player's velocity to the one the last hit gave it, on the axes it names. The
    /// M.U.G.E.N 1.1 documentation calls it obsolete, but common states still use it.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `x` | A number other than 0 sets the horizontal velocity to the hit's. | `0`: unchanged |
    /// | `y` | A number other than 0 sets the vertical velocity to the hit's. | `0`: unchanged |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 5030, Hit velocity]
    /// type = HitVelSet
    /// trigger1 = Time = 0
    /// x = 1
    /// y = 1
    /// ```
    HitVelocitySet(AxisParameters),
    /// # Reference
    ///
    /// - Names: `HitFallVel`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Sets the player's velocity to the bounce of its fall: the `fall.xvelocity` and
    /// `fall.yvelocity` of the hit that made it fall, or what `HitFallSet` set.
    ///
    /// It does something only while the player is being hit (`MoveType = H`). A positive x
    /// velocity moves the player forward, toward where it faces. When the hit had no
    /// `fall.xvelocity`, the x velocity is left as it is. It has no parameters.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 5101, Bounce]
    /// type = HitFallVel
    /// trigger1 = Time = 0
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// It acts whenever the player is being hit, falling or not, as in Ikemen-GO. The
    /// documentation says only in a falling state, which the states that use it are.
    HitFallVelocity,
    /// # Reference
    ///
    /// - Names: `HitFallDamage`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Takes the damage of a fall from the player's life: the `fall.damage` of the hit that made
    /// it fall.
    ///
    /// It does something only while the player is being hit (`MoveType = H`), and once: the
    /// damage is then used up. The damage is scaled by the player's defence, as `LifeAdd` scales
    /// it, and is at least 1 point. With the hit's `fall.kill = 0`, it leaves the player at least
    /// 1 life. It has no parameters.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 5100, Fall damage]
    /// type = HitFallDamage
    /// trigger1 = Time = 0
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// It acts whenever the player is being hit, falling or not, and the damage is scaled by the
    /// player's defence, as in Ikemen-GO. The documentation says only in a falling state, and
    /// says nothing of defence.
    HitFallDamage,
    /// # Reference
    ///
    /// - Names: `HitFallSet`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Changes the player's fall after a hit: whether it falls, and the velocity it bounces with.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | 1, or any number above 0, makes the player fall; 0 stops its fall. A negative number leaves the fall as it is. | `-1` |
    /// | `xvel` | The x velocity of the bounce, as a `HitDef`'s `fall.xvelocity`, which `HitFallVel` uses. | Unchanged |
    /// | `yvel` | The y velocity of the bounce, as a `HitDef`'s `fall.yvelocity`. | Unchanged |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 5000, No fall]
    /// type = HitFallSet
    /// trigger1 = Time = 0
    /// value = 0
    /// ```
    HitFallSet(HitFallSetParameters),
    /// # Reference
    ///
    /// - Names: `AttackDist`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Sets how near an opponent has to be to start guarding against the player's attack.
    ///
    /// It takes the place of the current `HitDef`'s `guard.dist`, or of the character's
    /// `[Size] attack.dist`. It lasts until the player enters a state without `hitdefpersist`, or
    /// a `HitDef` with a `guard.dist` fires. Only an attacking player (`MoveType = A`) makes
    /// opponents guard, and only those ahead of it.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | The distance, forward of the player, in the character's own units. It is a whole number: a fraction is dropped. | Required: without it the controller is left out |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Guard distance]
    /// type = AttackDist
    /// trigger1 = Time = 0
    /// value = 160
    /// ```
    AttackDistance {
        value: ExpressionId,
    },
    /// # Reference
    ///
    /// - Names: `AttackMulSet`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Sets how strong the player's attacks are: the damage they deal is multiplied by `value`.
    ///
    /// It counts on top of the character's `attack` constant: 2 deals twice what the character
    /// deals by default, guarded hits too. It lasts until another `AttackMulSet` changes it. A
    /// hit uses the multiplier the player has as it lands; a projectile, the one it had when the
    /// projectile was fired.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | What the damage is multiplied by. 1 is no change. | Required: without it the controller is left out |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 3000, Power up]
    /// type = AttackMulSet
    /// trigger1 = Time = 0
    /// value = 1.5
    /// ```
    AttackMultiplierSet {
        value: ExpressionId,
    },
    /// # Reference
    ///
    /// - Names: `DefenceMulSet`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Sets how much damage the player takes while it is being hit: the damage is multiplied by
    /// `value`.
    ///
    /// 0.5 halves the damage. It counts on top of the character's `defence` constant, and only
    /// while the player is being hit (`MoveType = H`): the hit that starts a combo isn't changed.
    /// It also scales life a `LifeAdd`, `TargetLifeAdd` or `HitFallDamage` takes then. It lasts
    /// until another `DefenceMulSet` changes it.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | What the damage is multiplied by. 1 is no change. | Required: without it the controller is left out |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -2, Half damage]
    /// type = DefenceMulSet
    /// trigger1 = Var(10) = 1
    /// value = 0.5
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// It counts only while the player is being hit, as in Ikemen-GO, and scales the life
    /// `LifeAdd` takes then, where the documentation says `LifeAdd` isn't scaled.
    DefenceMultiplierSet {
        value: ExpressionId,
    },
    /// # Reference
    ///
    /// - Names: `LifeAdd`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Adds to the player's life, or takes from it with a negative value.
    ///
    /// Life taken is scaled by the player's defence: its `defence` constant, raised after a fall,
    /// and `DefenceMulSet` while it is being hit. It is rounded, and is at least 1 point. Life
    /// given isn't scaled. The life stays between 0 and the most the player can have. Taking the
    /// last of a player's life knocks it out. A value of 0 does nothing.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | The life to add. A negative number takes life. | Required: without it the controller is left out |
    /// | `kill` | 0 leaves the player at least 1 life, and gives 1 to a player with none. | `1` |
    /// | `absolute` | 1 adds `value` as it is, without the player's defence. | `0` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 3000, Life cost]
    /// type = LifeAdd
    /// trigger1 = Time = 0
    /// value = -50
    /// kill = 0
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// `DefenceMulSet` scales the life it takes while the player is being hit, as in Ikemen-GO,
    /// where the documentation of `DefenceMulSet` says it doesn't.
    LifeAdd(LifeAddParameters),
    /// # Reference
    ///
    /// - Names: `LifeSet`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Sets the player's life. Setting it to 0 knocks the player out.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | The life the player has after it, kept between 0 and the most it can have. | Required: without it the controller is left out |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 3000, Full life]
    /// type = LifeSet
    /// trigger1 = Time = 0
    /// value = LifeMax
    /// ```
    LifeSet {
        value: ExpressionId,
    },
    /// # Reference
    ///
    /// - Names: `MoveHitReset`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Sets `MoveHit`, `MoveContact`, `MoveGuarded` and `MoveReversed` back to 0, as if the
    /// player's attack had touched no one. It has no parameters.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Ready for the next hit]
    /// type = MoveHitReset
    /// trigger1 = AnimElem = 4
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// It sets `MoveReversed` back to 0 too, as Ikemen-GO does.
    MoveHitReset,
    /// # Reference
    ///
    /// - Names: `HitAdd`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Adds hits to the combo counter of the player's side.
    ///
    /// It adds `value` to the player's `HitCount` and `UniqHitCount` too. When the player has
    /// targets, the first of them receives the hits, and the counter grows by them once. When it
    /// has none, each opponent (not a helper) that is being hit, or is in a combo, receives them,
    /// and the counter grows by them for each. An opponent at rest starts no combo.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | How many hits to add. 0 does nothing. | Required: without it the controller is left out |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 3000, Extra hits]
    /// type = HitAdd
    /// trigger1 = MoveHit = 1
    /// value = 2
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// It also adds to `HitCount` and `UniqHitCount`, and without a target it adds hits only
    /// against an opponent already in a combo, as in Ikemen-GO.
    HitAdd {
        value: ExpressionId,
    },
    /// # Reference
    ///
    /// - Names: `TargetBind`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Holds the player's targets at a place from it. The targets are the players its attacks
    /// have hit that are still being hit.
    ///
    /// The targets are put there at the end of the player's tick, and move as it moves. The x
    /// is forward of where the player faces now, so the targets turn round with it. A target
    /// stays held while it is a target: once it stops being hit, the player lets go of it.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `time` | The ticks it holds them. 0 lets go of them now; a negative time holds them as long as they are targets. | `1` |
    /// | `id` | Only the targets whose last hit had this `id`, a `HitDef`'s `id`. -1 is every target. | `-1` |
    /// | `pos` | Where, from the player's axis, as `x, y`: x forward of the player, y down. In the character's own units. | `0, 0` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 810, Hold the thrown player]
    /// type = TargetBind
    /// trigger1 = AnimElemTime(2) >= 0 && AnimElemTime(5) < 0
    /// pos = 58, 0
    /// ```
    TargetBind(BindParameters),
    /// # Reference
    ///
    /// - Names: `BindToTarget`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Moves the player to its target, at a place from the target's feet, middle or head.
    ///
    /// Only the first target named counts. The player is put there once. Then the target is held
    /// where it is from the player for `time` ticks, as [TargetBind](../targetbind/) holds it.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `time` | The ticks the target is held where it is from the player. 0 holds nothing; a negative time holds it as long as it is a target. | `1` |
    /// | `id` | The first target whose last hit had this `id`, a `HitDef`'s `id`. -1 is the first target. | `-1` |
    /// | `pos` | Where to go, as `x, y, place`: x forward of where the target faces, y down, from the target's `Foot` (its axis), `Mid` (its `size.mid.pos`) or `Head` (its `size.head.pos`). An x not written is 0; a y not written leaves the player's height. Only the first letter of the place is read; another word leaves the controller out. | `0`, the player's height, `Foot` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 3100, Ride the target]
    /// type = BindToTarget
    /// trigger1 = Time = 0
    /// pos = 20, 0, Mid
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// The player moves to the target once, and the target is then held from the player, as in
    /// Ikemen-GO: during the bind the target follows the player, not the player the target.
    BindToTarget(BindParameters),
    /// # Reference
    ///
    /// - Names: `TargetState`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Sends the player's targets to a state. The targets are the players its attacks have hit
    /// that are still being hit.
    ///
    /// The targets go to that state of the character whose states the controller is written in,
    /// and lose control: a throw puts the thrown player in the thrower's states. A target goes
    /// back to its own states with `SelfState`.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | The number of the state. A negative number does nothing. | Required: without it the controller is left out |
    /// | `id` | Only the targets whose last hit had this `id`, a `HitDef`'s `id`. -1 is every target. | `-1` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 810, Throw]
    /// type = TargetState
    /// trigger1 = AnimElem = 11
    /// value = 821
    /// ```
    TargetState {
        value: ExpressionId,
        id: Option<ExpressionId>,
    },
    /// # Reference
    ///
    /// - Names: `TargetLifeAdd`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Adds to the life of the player's targets, or takes from it with a negative value. The
    /// targets are the players its attacks have hit that are still being hit.
    ///
    /// Unless `absolute`, what is added is scaled by each target's defence, life given as well as
    /// life taken. Life taken is rounded, at least 1 point, and no more than the target has. The
    /// player's own `AttackMulSet` doesn't count. Taking the last of a target's life knocks it
    /// out.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | The life to add. A negative number takes life; 0 does nothing. | Required: without it the controller is left out |
    /// | `id` | Only the targets whose last hit had this `id`, a `HitDef`'s `id`. -1 is every target. | `-1` |
    /// | `kill` | 0 leaves each target at least 1 life. | `1` |
    /// | `absolute` | 1 adds `value` as it is, without the target's defence. | `0` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 810, Throw damage]
    /// type = TargetLifeAdd
    /// trigger1 = AnimElem = 11
    /// value = -78
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// The player's attack multiplier never scales it, and life given is scaled by the target's
    /// defence too, as in Ikemen-GO. The documentation has `absolute` leave out both the attack
    /// and the defence multipliers.
    TargetLifeAdd {
        life: LifeAddParameters,
        id: Option<ExpressionId>,
    },
    /// # Reference
    ///
    /// - Names: `TargetPowerAdd`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Adds to the power of the player's targets. The targets are the players its attacks have
    /// hit that are still being hit.
    ///
    /// A target that is a helper gets none, unless it is a `helpertype = player` helper, as in
    /// Ikemen-GO.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | The power to add. A negative number takes power. | Required: without it the controller is left out |
    /// | `id` | Only the targets whose last hit had this `id`, a `HitDef`'s `id`. -1 is every target. | `-1` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 3000, Drain power]
    /// type = TargetPowerAdd
    /// trigger1 = MoveHit = 1
    /// value = -500
    /// ```
    TargetPowerAdd {
        value: ExpressionId,
        id: Option<ExpressionId>,
    },
    /// # Reference
    ///
    /// - Names: `TargetFacing`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Turns the player's targets to face the way the player faces, or the other way. The
    /// targets are the players its attacks have hit that are still being hit.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | A number above 0 turns the targets the way the player faces; below 0, the other way. 0 does nothing. | Required: without it the controller is left out |
    /// | `id` | Only the targets whose last hit had this `id`, a `HitDef`'s `id`. -1 is every target. | `-1` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 810, Turn the target]
    /// type = TargetFacing
    /// trigger1 = AnimElem = 6
    /// value = -1
    /// ```
    TargetFacing {
        value: ExpressionId,
        id: Option<ExpressionId>,
    },
    /// # Reference
    ///
    /// - Names: `TargetVelSet`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Sets the velocity of the player's targets. The targets are the players its attacks have
    /// hit that are still being hit.
    ///
    /// A part that isn't written keeps its value. Velocities are in the player's own units.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `x` | The horizontal velocity, forward of where each target faces. | Unchanged |
    /// | `y` | The vertical velocity: a negative value moves the target up, a positive one down. | Unchanged |
    /// | `id` | Only the targets whose last hit had this `id`, a `HitDef`'s `id`. -1 is every target. | `-1` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 820, Throw the target]
    /// type = TargetVelSet
    /// trigger1 = AnimElem = 3
    /// x = -4
    /// y = -6
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// `x` is forward of where each target faces, as in Ikemen-GO and as for `TargetVelAdd`. The
    /// documentation says forward of where the player faces.
    TargetVelocitySet {
        axes: AxisParameters,
        id: Option<ExpressionId>,
    },
    /// # Reference
    ///
    /// - Names: `TargetVelAdd`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Adds to the velocity of the player's targets. The targets are the players its attacks have
    /// hit that are still being hit.
    ///
    /// A part that isn't written is left as it is. Velocities are in the player's own units.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `x` | Added to the horizontal velocity, forward of where each target faces. | `0` |
    /// | `y` | Added to the vertical velocity: a negative value moves the target up, a positive one down. | `0` |
    /// | `id` | Only the targets whose last hit had this `id`, a `HitDef`'s `id`. -1 is every target. | `-1` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 820, Pull the target down]
    /// type = TargetVelAdd
    /// trigger1 = 1
    /// y = 0.45
    /// ```
    TargetVelocityAdd {
        axes: AxisParameters,
        id: Option<ExpressionId>,
    },
    /// # Reference
    ///
    /// - Names: `TargetDrop`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Lets go of the player's targets, but those whose last hit had a given `id`. The targets
    /// are the players its attacks have hit that are still being hit.
    ///
    /// A target let go of stays in the state it is in. If the player held it, it is held no more.
    /// Target controllers, and the `Target` redirection, no longer reach it. Throws use it to
    /// throw one opponent only.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `excludeid` | Keeps the targets whose last hit had this `id`, a `HitDef`'s `id`. A negative number lets go of every target. | `-1` |
    /// | `keepone` | A number other than 0 keeps only one of those, picked at random. | `1` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 800, One target only]
    /// type = TargetDrop
    /// trigger1 = Time = 0
    /// excludeid = 800
    /// keepone = 1
    /// ```
    TargetDrop(TargetDropParameters),
    /// Where its parameters are in [`CharacterStates`](crate::CharacterStates).
    ///
    /// # Reference
    ///
    /// - Names: `Explod`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Shows one of the character's actions, or one of the fight's, by itself for a while: a
    /// spark, a flash, dust, a glow. It moves on its own, can follow a player, and goes after a
    /// time or once its action has played. Triggers such as `NumExplod` count it, and
    /// [ModifyExplod](../modifyexplod/), [RemoveExplod](../removeexplod/) and
    /// [ExplodBindTime](../explodbindtime/) change it, by its `ID`.
    ///
    /// The fight shows at most `ExplodMax` explods at once (`mugen.cfg`, 256 by default), hit
    /// sparks, dust and what [GameMakeAnim](../gamemakeanim/) shows included. With no room left,
    /// nothing is made. Positions, velocities and accelerations are in the character's own units.
    ///
    /// ## Parameters
    ///
    /// ### What it shows
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `anim` | The action to play. An `F` before the number takes it from the fight's effects (`fightfx.air`), as in `F60`; an `S`, or nothing, from the character's own. A number the actions don't have makes nothing. | The character's action 0 |
    /// | `ID` | The explod's number, for the triggers and controllers that name explods. A negative one is 0. | `0` |
    /// | `removetime` | How long it shows, in ticks. -1 keeps it until something removes it; -2, or any lower number, removes it once its action has played through. | `-2` |
    /// | `scale` | What its width and height are multiplied by, as `x, y`. | `1, 1` |
    /// | `angle` | How far it is turned, in degrees. | `0` |
    /// | `xangle`, `yangle` | How far it is turned in depth, about the horizontal and the vertical axis, in degrees. | `0` |
    /// | `sprpriority` | Where it is drawn among players and other explods: a higher number is drawn over a lower one. | `0` |
    /// | `ontop` | 1 draws it over everything on the stage, its front layers included. It wins over `sprpriority`. | `0` |
    /// | `shadow` | 0 casts no shadow. Up to three values, red, green and blue, give the shadow that colour; a negative red gives it the stage's shadow colour. | `0`: no shadow |
    /// | `trans` | How it is blended: `default` (as its action says), `none`, `add`, `add1`, `addalpha` or `sub`, as in [Trans](../trans/). A word it doesn't know counts as not written. | As its action says |
    /// | `alpha` | The weights of an adding `trans`, as `source, destination`, each from 0 to 256. It is read only after a `trans` word it knows. | The `trans` type's own |
    /// | `ownpal` | 1 keeps its colours as they are: the player's later `PalFX` and `RemapPal` don't change it. With 0 it shows them. | `0`, or `1` for an action of the fight's |
    /// | `remappal` | With `ownpal = 1` and one of the character's actions, draws all its sprites in this palette, as `group, item`. A group of -1 does nothing. | `-1, 0` |
    ///
    /// ### Where it goes and how it moves
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `postype` | What `pos` counts from: `p1` the player's axis, `p2` its opponent's, `front` and `back` the edge of the screen the player faces and the one behind it, `left` and `right` the screen's edges, `none` the middle of the stage at the floor. It is read by its first letter, and the second for `p2`. A word with another first letter leaves the controller out. | `p1` for a character whose `mugenversion` is below 1.1, `none` for 1.1 and up |
    /// | `space` | `stage`: it is on the stage, and moves and zooms with the camera. `screen`: it is on the screen, from its top left corner, and the camera doesn't move it. A word it doesn't know counts as not written; written blank, it leaves the controller out. | `screen` for `front`, `back`, `left` and `right`, else `stage` |
    /// | `pos` | Where it shows, as `x, y`, from what `postype` says. With `p1` or `p2`, x counts forward of where that player faces. A positive y is down. | `0, 0` |
    /// | `random` | Moves it a random amount from `pos`, up to half of each value either way, as `x, y`. | `0, 0` |
    /// | `facing` | -1 turns it the other way from the way its `postype` faces it. | `1` |
    /// | `vfacing` | -1 draws it upside down. | `1` |
    /// | `vel` | Its velocity, as `x, y`, x toward the way it faces. `velocity` is read when `vel` isn't written. | `0, 0` |
    /// | `accel` | What is added to its velocity on each tick, as `x, y`. | `0, 0` |
    /// | `bindID` | Whom it follows while `bindtime` lasts, at its `pos` from them. -1 is the player its `postype` names, or the one that made it; another number is the player or helper with that `ID`. -2 follows nobody, but a `p1` or `p2` explod on the stage follows its player all the same. One on the screen follows nobody. | `-2` |
    /// | `bindtime` | How many ticks it follows that player. -1 follows for ever. | `1` |
    ///
    /// ### Pauses and hits
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `pausemovetime` | How many ticks old it can be and still move during a `Pause`: once that old, a pause holds it. -1 and -2 always move it; a lower number never does. | `0` |
    /// | `supermovetime` | The same, for a `SuperPause`. | `0` |
    /// | `supermove` | Old: 1 always moves it during a `SuperPause`, 0 never. A `supermovetime` written wins over it. | `0` |
    /// | `ignorehitpause` | 0 holds it while the player that made it is held by a hit. | `1` |
    /// | `removeongethit` | 1 removes it when the player that made it is hit. A guarded hit doesn't. | `0` |
    ///
    /// A `postype` written blank, or a value that isn't an expression that reads, leaves the
    /// controller out, and the rest of the character still loads.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Fireball glow]
    /// type = Explod
    /// trigger1 = Time = 3
    /// anim = 1050
    /// ID = 1050
    /// postype = p1
    /// pos = 40, -60
    /// bindtime = -1
    /// removetime = -2
    /// sprpriority = 3
    /// ownpal = 1
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// - `anim` isn't required: without it the explod plays the character's action 0. Games use
    ///   such explods, scaled to nothing, as flags that `NumExplod` counts.
    /// - `random` moves it by any amount up to half of each value either way, fractions included,
    ///   as in Ikemen-GO.
    /// - `shadow` takes a colour, from Ikemen-GO.
    /// - `supermove = 1` moves the explod through super pauses, as `supermovetime = -1` does,
    ///   where the documentation keeps it until the pause ends.
    /// - `ExplodMax` counts hit sparks, dust and `GameMakeAnim` too, for the whole fight, as the
    ///   stock `mugen.cfg` says; Ikemen-GO gives each player that many.
    Explod(u32),
    /// Where its parameters are in [`CharacterStates`](crate::CharacterStates).
    ///
    /// # Reference
    ///
    /// - Names: `ModifyExplod`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Changes the player's explods that have its `ID`: what it writes changes, and what it
    /// leaves out stays as it was. Each value is worked out once, so a `random` puts them all in
    /// the same place.
    ///
    /// It takes the parameters of [Explod](../explod/), but for `anim` and `ownpal`: an explod's
    /// action and its own palette stay as they were made. Where an explod is and how it moves
    /// (`pos`, `random`, `space`, `vel`, `accel`, `facing`, `vfacing`) change only when
    /// `postype` is written too: the explod is then placed again, as a new one would be.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `ID` | Which explods it changes. -1 changes every explod of the player. | `-1` |
    /// | `postype` | Places the explods again from here, with `pos`, `random`, `space`, `vel`, `accel`, `facing` and `vfacing`, as an `Explod` does. Without `bindtime`, one on the stage keeps the time it had left to follow its player, or follows for one tick. | Where they are stays |
    /// | `bindID` | Without `postype`, changes only whom they follow, at the same offset, for the time they have left: -1 the player itself, -2 nobody. One on the screen follows nobody. | Whom they follow stays |
    /// | `remappal` | For an explod of the character's actions with its own palette (`ownpal = 1`), draws its palette 1,1 in this one, as `group, item`. A group of -1 draws it as itself again. | No change |
    /// | `removetime` | As `Explod`'s, counted from when the explod was made: one already older goes at once. | No change |
    /// | `bindtime`, `pausemovetime`, `supermovetime`, `supermove`, `scale`, `angle`, `xangle`, `yangle`, `sprpriority`, `ontop`, `shadow`, `trans`, `alpha`, `removeongethit`, `ignorehitpause` | As `Explod`'s. Of `shadow`, only the colours written change. | No change |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Fade the glow]
    /// type = ModifyExplod
    /// trigger1 = Time = 20
    /// ID = 1050
    /// trans = add
    /// alpha = 128, 128
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// The documentation says only that it takes `Explod`'s parameters. These follow Ikemen-GO:
    /// place and movement change only with `postype`, `remappal` changes palette 1,1 alone, and a
    /// `remappal` group of -1 undoes it, where for `Explod` it does nothing.
    ModifyExplod(u32),
    /// # Reference
    ///
    /// - Names: `RemoveExplod`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Removes the player's explods: all of them, or those with an `ID`. What its
    /// [GameMakeAnim](../gamemakeanim/) shows counts as one of its explods with `ID` 0, and goes
    /// too.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `ID` | The `ID` of the explods to remove. -1, or any lower number, removes them all. | All the player's explods |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Glow off]
    /// type = RemoveExplod
    /// trigger1 = MoveContact
    /// ID = 1050
    /// ```
    RemoveExplod {
        id: Option<ExpressionId>,
    },
    /// # Reference
    ///
    /// - Names: `ExplodBindTime`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Changes how long the player's explods follow whom they are bound to: all of them, or those
    /// with an `ID`. Once that time is over, an explod stays where it is, and moves only by its
    /// velocity.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `ID` | The `ID` of the explods to change. -1, or any lower number, changes them all. | All the player's explods |
    /// | `time` | How many ticks they go on following. -1, or any lower number, follows for ever; 0 lets go at once. `value` is read when `time` isn't written. | `1` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Let the glow go]
    /// type = ExplodBindTime
    /// trigger1 = Time = 15
    /// ID = 1050
    /// time = 0
    /// ```
    ExplodBindTime {
        id: Option<ExpressionId>,
        time: Option<ExpressionId>,
    },
    /// `PalFX`. Where its parameters are in [`CharacterStates`](crate::CharacterStates).
    ///
    /// # Reference
    ///
    /// - Names: `PalFX`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Changes the player's colours for a while: a flash, a glow, a fade to grey. It replaces the
    /// one the player shows, if any.
    ///
    /// Its explods and helpers that don't keep their own palette (`ownpal`) show it too. A helper
    /// like that shows its parent's colours, so a `PalFX` it runs shows nothing. Each colour
    /// first goes toward grey by `color`, is inverted by `invertall`, gets `add` and the wave of
    /// `sinadd` added, then is multiplied by `mul` / 256. The effect counts its time on the ticks
    /// the player runs. A hit's `palfx` parameters start the same effect on the player hit.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `time` | How many ticks it lasts. -1, or any negative number, lasts until another replaces it; 0 ends the one the player shows. | `0` |
    /// | `add` | Added to red, green and blue, as `r, g, b`. | `0, 0, 0` |
    /// | `mul` | What red, green and blue are multiplied by, in 256ths: 256 leaves a colour as it is. | `256, 256, 256` |
    /// | `sinadd` | A wave added to red, green and blue, as `r, g, b, period`: each value is how far it goes up and down, and the period is how many ticks a whole wave takes. A negative period starts the wave downward. | `0, 0, 0, 0`: no wave |
    /// | `invertall` | 1 inverts the colours, as in a film negative. | `0` |
    /// | `color` | How much colour is left, from 0 (grey) to 256 (all of it). | `256` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 3000, Red flash]
    /// type = PalFX
    /// trigger1 = Time = 0
    /// time = 12
    /// add = 128, 0, 0
    /// mul = 256, 192, 192
    /// sinadd = 64, 0, 0, 6
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// Without `time`, it lasts 0 ticks, and so ends the effect the player shows, as in
    /// Ikemen-GO. The documentation gives no default.
    PaletteEffect(u32),
    /// `BGPalFX`: a palette effect on the stage. Its parameters are a `PalFX`'s.
    ///
    /// # Reference
    ///
    /// - Names: `BGPalFX`
    /// - Origin: 1.1
    /// - Support: partial
    ///
    /// Changes the colours of the stage for a while, as [PalFX](../palfx/) does to a player. The
    /// fight screen (life bars and the rest) isn't changed. It replaces the one the stage
    /// shows, if any, whichever player runs it.
    ///
    /// Its time counts on every tick, pauses included. An [AllPalFX](../allpalfx/) running at the
    /// same time adds to it on the stage. A new round ends it.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `time` | How many ticks it lasts. -1, or any negative number, lasts until another replaces it; 0 ends the one the stage shows. | `0` |
    /// | `add` | Added to red, green and blue, as `r, g, b`. | `0, 0, 0` |
    /// | `mul` | What red, green and blue are multiplied by, in 256ths: 256 leaves a colour as it is. | `256, 256, 256` |
    /// | `sinadd` | A wave added to red, green and blue, as `r, g, b, period`, as in `PalFX`. | `0, 0, 0, 0`: no wave |
    /// | `invertall` | 1 inverts the colours. | `0` |
    /// | `color` | How much colour is left, from 0 (grey) to 256 (all of it). | `256` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 3000, Darken the stage]
    /// type = BGPalFX
    /// trigger1 = Time = 0
    /// time = 60
    /// mul = 96, 96, 128
    /// color = 128
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// It changes the stage alone, as in Ikemen-GO: the documentation says it changes the life
    /// bars too.
    BackgroundPaletteEffect(u32),
    /// `AllPalFX`: a palette effect on everything shown. Its parameters are a `PalFX`'s.
    ///
    /// # Reference
    ///
    /// - Names: `AllPalFX`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Changes the colours of everything shown for a while: the stage, the fight screen, every
    /// player and every explod, whatever their `ownpal`. It works as [PalFX](../palfx/) does to a
    /// player, and replaces the one shown, if any, whichever player runs it.
    ///
    /// It goes on top of each player's own `PalFX`, and of a [BGPalFX](../bgpalfx/) on the
    /// stage. Its time counts on every tick, pauses included. A new round ends it.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `time` | How many ticks it lasts. -1, or any negative number, lasts until another replaces it; 0 ends the one shown. | `0` |
    /// | `add` | Added to red, green and blue, as `r, g, b`. | `0, 0, 0` |
    /// | `mul` | What red, green and blue are multiplied by, in 256ths: 256 leaves a colour as it is. | `256, 256, 256` |
    /// | `sinadd` | A wave added to red, green and blue, as `r, g, b, period`, as in `PalFX`. | `0, 0, 0, 0`: no wave |
    /// | `invertall` | 1 inverts the colours. | `0` |
    /// | `color` | How much colour is left, from 0 (grey) to 256 (all of it). | `256` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 3000, Everything goes grey]
    /// type = AllPalFX
    /// trigger1 = Time = 0
    /// time = 90
    /// color = 0
    /// ```
    AllPaletteEffect(u32),
    /// `EnvColor`.
    ///
    /// # Reference
    ///
    /// - Names: `EnvColor`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Fills the screen with one colour for a while, over the stage, which is hidden while it
    /// shows. Hit sparks, explods with `ontop` and the fight screen's upper layers stay over it.
    /// A new one replaces the one shown, and a new round ends it.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | The colour, as `r, g, b`, each from 0 to 255. A number outside that range wraps round: 256 is 0, -1 is 255. Written with fewer than three values, or blank, it leaves the controller out. | `255, 255, 255`: white |
    /// | `time` | How many ticks it shows. -1, or any negative number, shows it until another `EnvColor` replaces it; 0 ends the one shown. | `1` |
    /// | `under` | 1 draws it under the players, their projectiles and explods, so they show over it. | `0` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 3000, White flash]
    /// type = EnvColor
    /// trigger1 = Time = 0
    /// value = 255, 255, 255
    /// time = 4
    /// ```
    EnvironmentColor(EnvironmentColorParameters),
    /// `Trans`.
    ///
    /// # Reference
    ///
    /// - Names: `Trans`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Blends the player with what is behind it for this tick, in place of what its action
    /// says. Run it on every tick the blend should show.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `trans` | How the player is blended: `default` (as its action says), `none` (opaque), `add` (added, weights 256, 256), `add1` (added, weights 256, 128), `addalpha` (added, weights 256, 0) or `sub` (subtracted). A word it doesn't know counts as not written. | `default` |
    /// | `alpha` | The weights of an adding `trans`, as `source, destination`, each from 0 to 256: how much of the player and of what is behind it show. A value left out keeps the type's own. It is read only after a `trans` word it knows. | The `trans` type's own |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 3000, Fade in]
    /// type = Trans
    /// trigger1 = Time < 256
    /// trans = add
    /// alpha = Time, 256 - Time
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// `trans` isn't required: without it, or with a word it doesn't know, the controller does
    /// nothing.
    Trans(TransParameters),
    /// `AngleDraw`.
    ///
    /// # Reference
    ///
    /// - Names: `AngleDraw`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Draws the player turned about its axis, and scaled, for this tick. The angle is the one
    /// [AngleSet](../angleset/), [AngleAdd](../angleadd/) and [AngleMul](../anglemul/) keep. A
    /// positive angle turns a player facing right counter-clockwise, and one facing left the
    /// other way. It changes only the drawing: the player's boxes stay as they are.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | Sets the angle kept first, in degrees, as `AngleSet` does. | The angle kept |
    /// | `scale` | What the player's drawing is multiplied by, as `x, y`. Two `AngleDraw`s on one tick multiply each other. | `1, 1` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1100, Spin]
    /// type = AngleDraw
    /// trigger1 = 1
    /// value = Time * 15
    /// ```
    AngleDraw(AngleDrawParameters),
    /// `AngleSet`, `AngleAdd` and `AngleMul`: the angle the player is drawn at, kept.
    ///
    /// # Reference
    ///
    /// - Names: `AngleSet`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Sets the angle [AngleDraw](../angledraw/) turns the player by, in degrees. The angle is
    /// kept from tick to tick; it starts at 0. [AngleAdd](../angleadd/) and
    /// [AngleMul](../anglemul/) change it.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | The angle, in degrees. | `0` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1100, Start upright]
    /// type = AngleSet
    /// trigger1 = Time = 0
    /// value = 0
    /// ```
    AngleSet {
        value: Option<ExpressionId>,
    },
    /// # Reference
    ///
    /// - Names: `AngleAdd`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Adds to the angle [AngleDraw](../angledraw/) turns the player by, in degrees. The angle
    /// is kept from tick to tick, as [AngleSet](../angleset/) says.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | The degrees to add. | `0` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1100, Turn a little more]
    /// type = AngleAdd
    /// trigger1 = 1
    /// value = 10
    /// ```
    AngleAdd {
        value: Option<ExpressionId>,
    },
    /// # Reference
    ///
    /// - Names: `AngleMul`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Multiplies the angle [AngleDraw](../angledraw/) turns the player by. The angle is kept
    /// from tick to tick, as [AngleSet](../angleset/) says.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | What the angle is multiplied by. | `0`: the angle goes back to 0 |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1100, Slow the spin]
    /// type = AngleMul
    /// trigger1 = 1
    /// value = 0.9
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// `value` isn't required: without it the angle is multiplied by 0, as in Ikemen-GO. The
    /// same goes for `AngleSet` and `AngleAdd`, where a missing `value` counts as 0.
    AngleMultiply {
        value: Option<ExpressionId>,
    },
    /// `VictoryQuote`: which of the character's quotes it says if it wins the match.
    ///
    /// # Reference
    ///
    /// - Names: `VictoryQuote`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Chooses the quote the player says on the victory screen if its side wins the match. The
    /// quotes are the `victory0` to `victory99` of the `[Quotes]` section of its constants. The
    /// choice is kept for the rest of the match, until another `VictoryQuote` changes it. Only the
    /// winning side's first player (in Turns, the one fighting at the end) says its quote. A
    /// helper's `VictoryQuote` does nothing.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | The quote's number, from 0 to 99. A number the character has no quote for shows an empty quote. Any other number draws one of its quotes at random. | `-1`: one at random |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 3000, Quote for the super finish]
    /// type = VictoryQuote
    /// trigger1 = Time = 0
    /// value = 3
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// A number from 0 to 99 the character has no quote for shows an empty quote rather than
    /// one at random, as in Ikemen-GO.
    VictoryQuote {
        value: Option<ExpressionId>,
    },
    /// Where its parameters are in [`CharacterStates`](crate::CharacterStates).
    ///
    /// # Reference
    ///
    /// - Names: `AfterImage`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Leaves a trail of fading copies of the player behind it. As the player runs, it records
    /// what the player shows and where, and draws some of those records behind the player, each
    /// older one darker. They keep the turn and scale [AngleDraw](../angledraw/) gave the player.
    /// [AfterImageTime](../afterimagetime/) changes how long it lasts.
    ///
    /// A player has one after-image at a time: a new `AfterImage` starts it again, from no
    /// records. The fight runs at most `AfterImageMax` of them at once (`mugen.cfg`, 16 by
    /// default), projectiles' included; with none free, nothing starts.
    ///
    /// The newest image's colours go toward grey by `palcolor`, are inverted by `palinvertall`,
    /// get `palbright` added, and are multiplied by `palcontrast` / 256. Each older image adds
    /// `paladd` once more and multiplies by `palmul` once more; the first older one adds
    /// `palpostbright` too.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `time` | How many ticks it records. What it took goes on showing until it is too old to draw. -1, or any negative number, lasts until another `AfterImage` replaces it; 0 ends it at once. | `1` |
    /// | `length` | How many records it keeps, up to 60. It keeps one less than this: 1 or less shows nothing. | `20` |
    /// | `timegap` | It records on one tick of every this many: 3 records every third tick. Below 1 is 1. | `1` |
    /// | `framegap` | It draws one record of every this many, from the one this many back: 4 draws the 4th newest, the 8th, the 12th and so on. Below 1 is 4. | `4` |
    /// | `palcolor` | How much colour is left, from 0 (grey) to 256 (all of it). | `256` |
    /// | `palinvertall` | 1 inverts the colours. | `0` |
    /// | `palbright` | Added to red, green and blue, as `r, g, b`. | `30, 30, 30` |
    /// | `palcontrast` | What red, green and blue are multiplied by, in 256ths. | `120, 120, 220` |
    /// | `palpostbright` | Added to red, green and blue from the second image on, as `r, g, b`. | `0, 0, 0` |
    /// | `paladd` | Added once more to each older image, as `r, g, b`. | `10, 10, 25` |
    /// | `palmul` | What each older image is multiplied by once more, as `r, g, b`. | `0.65, 0.65, 0.75` |
    /// | `trans` | How the images are blended: `none`, `add`, `add1`, `addalpha` or `sub`. `default`, or a word it doesn't know, keeps what each image's frame says. | As each frame says |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1100, Trail]
    /// type = AfterImage
    /// trigger1 = Time = 0
    /// time = 30
    /// length = 12
    /// framegap = 3
    /// trans = add
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// These follow Ikemen-GO:
    ///
    /// - Without `trans`, the images are blended as their frames say, where the documentation
    ///   makes them opaque.
    /// - `palpostbright` isn't added to the newest image, only from the second one on.
    /// - It keeps one record less than `length`.
    AfterImage(u32),
    /// # Reference
    ///
    /// - Names: `AfterImageTime`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Changes how long the player's [AfterImage](../afterimage/) goes on recording, counting
    /// again from now. With no after-image running, it does nothing.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `time` | How many more ticks it records. 0 or 1 ends it at once; -1, or any negative number, makes it last until another `AfterImage` replaces it. `value` is read when `time` isn't written. | Without either, the controller does nothing |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1100, End the trail]
    /// type = AfterImageTime
    /// trigger1 = AnimTime = 0
    /// time = 0
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// A `time` of 1 ends the after-image, as 0 does, as in Ikemen-GO: an after-image of one
    /// tick draws nothing.
    AfterImageTime {
        time: Option<ExpressionId>,
    },
    /// `EnvShake`.
    ///
    /// # Reference
    ///
    /// - Names: `EnvShake`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Shakes the stage, and everything on it, up and down for a while. The fight screen stays
    /// still. There is one shake at a time: a new one replaces the one running, and a shake
    /// goes on through pauses. On each tick, the stage moves by `ampl` times the sine of `phase`
    /// plus `freq` for each tick gone, in degrees.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `time` | How many ticks it shakes. | `0`: it ends the shake running |
    /// | `freq` | How fast it shakes, in degrees a tick, from 0 (slow) to 180 (fast). A negative one is 0. | `60` |
    /// | `ampl` | How far it shakes, in the character's own units, cut to whole game units. A negative one moves the stage down first. | `-4` |
    /// | `phase` | Where in its swing it starts, in degrees. | `90` when `freq` is 90 or more, else `0` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 3000, Ground slam]
    /// type = EnvShake
    /// trigger1 = Time = 10
    /// time = 20
    /// freq = 120
    /// ampl = -6
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// `time` isn't required: without it the controller ends the shake running, as in
    /// Ikemen-GO.
    EnvironmentShake(ShakeParameters),
    /// `FallEnvShake`: the shake the last hit left for a fall.
    ///
    /// # Reference
    ///
    /// - Names: `FallEnvShake`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Shakes the stage with the `fall.envshake` parameters of the last hit the player took, as
    /// [EnvShake](../envshake/) would. It shakes only while `GetHitVar(fall.envshake.time)` isn't
    /// 0, and sets it to 0, so it shakes once for each hit. The stock `common1.cns` runs it when
    /// a falling player hits the ground.
    ///
    /// It has no parameters.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 5100, Shake as I land]
    /// type = FallEnvShake
    /// trigger1 = Time = 0
    /// ```
    FallEnvironmentShake,
    /// # Reference
    ///
    /// - Names: `MakeDust`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Raises a small cloud of dust near the player: the fight's action 120, played once and
    /// drawn over the players. Each player raises at most one cloud every `spacing` ticks, its
    /// `MakeDust` and the dust the fight raises under it by itself together. It is an old
    /// controller: an [Explod](../explod/) can show the same.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `pos` | Where the cloud shows, as `x, y` from the player's axis, x forward of where it faces. | `0, 0` |
    /// | `pos2` | Where a second cloud shows, on the same tick. Without it, there is no second cloud. | No second cloud |
    /// | `spacing` | How many ticks the player waits between clouds. Below 1 is 1. | `3` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 100, Dust as I run]
    /// type = MakeDust
    /// trigger1 = 1
    /// pos = -5, 0
    /// spacing = 4
    /// ```
    MakeDust(DustParameters),
    /// `GameMakeAnim`: one of the fight's actions, shown by itself.
    ///
    /// # Reference
    ///
    /// - Names: `GameMakeAnim`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Shows one of the fight's actions (`fightfx.air`) near the player, played once. It is an
    /// old controller: an [Explod](../explod/) can show the same. What it shows counts as one of
    /// the player's explods with `ID` 0, for `NumExplod` and [RemoveExplod](../removeexplod/),
    /// takes room among the fight's `ExplodMax`, and holds still during a pause. A number the
    /// fight's actions don't have shows nothing.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `value` | The number of the fight's action. | `0` |
    /// | `under` | 1 draws it under the players; 0 over them. | `0` |
    /// | `pos` | Where it shows, as `x, y` from the player's axis, x forward of where it faces. | `0, 0` |
    /// | `random` | Moves it a random amount up to half of this, either way, on x and on y apart. | `0` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 3000, Charge spark]
    /// type = GameMakeAnim
    /// trigger1 = Time = 0
    /// value = 100
    /// pos = 0, -60
    /// ```
    GameMakeAnim(GameAnimationParameters),
    /// `RemapPal`.
    ///
    /// # Reference
    ///
    /// - Names: `RemapPal`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Draws the player's sprites that use one of its palettes in another of its palettes. It
    /// stays until another `RemapPal` changes it. Its explods and helpers that don't keep their
    /// own palette (`ownpal`) show it too. A helper like that shows its parent's palettes, so a
    /// `RemapPal` it runs shows nothing.
    ///
    /// The stock `common1.cns` uses it as a round starts to draw the character in the palette
    /// its player chose.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `source` | The palette to draw differently, as `group, item`. A group of -1 draws every palette in `dest`, and removes every other remap. | `-1, 0` |
    /// | `dest` | The palette to draw it in, as `group, item`. A group of -1, or the same palette as `source`, draws `source` as itself again. With both groups at -1, as when neither is written, every remap is removed. | `-1, 0` |
    ///
    /// A player has up to 8 remaps at once. Past that, a remap fails unless its `source` is
    /// remapped already. Remaps don't follow on from each other: with 1,0 drawn as 2,0 and 2,0 as
    /// 3,0, 1,0 is still drawn as 2,0.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 3000, Shadow colours]
    /// type = RemapPal
    /// trigger1 = Time = 0
    /// source = 1, 1
    /// dest = 1, 3
    /// ```
    RemapPalette(PaletteRemapParameters),
    /// Where its parameters are in [`CharacterStates`](crate::CharacterStates).
    ///
    /// # Reference
    ///
    /// - Names: `ForceFeedback`
    /// - Origin: 1.1
    /// - Support: partial
    ///
    /// Rumbles a player's game pad. Only a player's pad rumbles, not a helper's: when the pad it
    /// would rumble is a helper's, or with `self = 0` there is no opponent, it does nothing. The rumble keeps its
    /// starting strength to the end: how `ampl` changes over time isn't followed.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `waveform` | Which motors run: `sine` the large, slow one, `square` the small, fast one, `sinesquare` both, `off` stops the rumble running. Written blank, or as another word, it leaves the controller out. | `sine` |
    /// | `time` | How many ticks it rumbles. | `60` |
    /// | `ampl` | How hard it rumbles, from 0 to 255, then how that changes on each tick, as `start, d1, d2, d3`. Only the start counts. | `128, 0, 0, 0` |
    /// | `freq` | Read and ignored, as in M.U.G.E.N 1.1. | — |
    /// | `self` | 1 rumbles the pad of the player that runs it; 0, its opponent's. | `1` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 5000, Rumble when hit]
    /// type = ForceFeedback
    /// trigger1 = Time = 0
    /// waveform = sinesquare
    /// time = 15
    /// ampl = 200
    /// self = 1
    /// ```
    ForceFeedback(u32),
    /// Where its `HitDef` and its own parameters are in
    /// [`CharacterStates`](crate::CharacterStates).
    ///
    /// # Reference
    ///
    /// - Names: `Projectile`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Fires a projectile: an attack that leaves the player and flies by itself, playing an
    /// action of the player's own. It hits as a [HitDef](../hitdef/) does, and takes all of
    /// `HitDef`'s parameters as well as its own.
    ///
    /// It starts where `offset` and `postype` say, facing the way the player faces, and moves at
    /// its `velocity`. It turns round when its velocity takes it back. It ends when it goes past
    /// one of its bounds, when its `projremovetime` runs out, when it has given its last hit,
    /// and when another projectile or a player's attack cancels it. As it ends it can play one
    /// last action, which depends on how it ended. A projectile that a helper fires belongs at
    /// once to the root player: it counts among the root's, and its hits are the root's. The
    /// helper works out its parameters, and where it starts.
    ///
    /// A player has at most `PlayerProjectileMax` projectiles at once (32 in the stock
    /// `mugen.cfg`), its helpers' included. Past that, a `Projectile` fires nothing. While the
    /// player lies down, none of its projectiles can hit.
    ///
    /// ## Parameters
    ///
    /// ### Its attack
    ///
    /// Every parameter of [HitDef](../hitdef/) is read as it is there. `sparkxy`, `mindist`,
    /// `maxdist`, `snap` and the hit velocities count from the projectile and the way it faces,
    /// not from the player. These work differently:
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `pausetime` | The ticks the projectile stops, then the ticks the target shakes, on a hit. The player that fired it doesn't stop. | `0, 0` |
    /// | `guard.pausetime` | The same, on a guard. | `pausetime` |
    /// | `air.juggle` | The juggle points the projectile's first hit on a falling target costs. Its later hits cost none. | `0` |
    /// | `guard.dist` | How near the projectile an opponent has to be, in front of it, to start guarding. | The character's `[Size] proj.attack.dist` |
    /// | `hitonce`, `p1sprpriority`, `p1facing`, `p1getp2facing` | Do nothing on a projectile. | — |
    ///
    /// ### How it flies
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `velocity` | Its velocity when fired, as `x, y`: x forward of where it faces, a negative y up. | `0, 0` |
    /// | `accel` | Added to its velocity on each tick. | `0, 0` |
    /// | `velmul` | What its velocity is multiplied by on each tick. | `1, 1` |
    /// | `remvelocity` | Its velocity while it plays its last action, whatever ended it. Nothing speeds it up or slows it down then. | `0, 0` |
    /// | `projedgebound` | How far past the screen's edges it can go before it ends. | `40` in a character 320 wide, scaled to its `localcoord` |
    /// | `projstagebound` | How far past the stage's edges it can go, in the way it moves, before it ends. | `40` in a character 320 wide, scaled to its `localcoord` |
    /// | `projheightbound` | The highest and the lowest it can go, as `high, low`: -240 is 240 above the floor. Moving past either, it ends. | `-240, 1` in a character 320 wide, scaled to its `localcoord` |
    /// | `projremovetime` | The ticks it flies before it ends. -1 sets no time. -2 or less ends it when its action has played through. | `-1` |
    /// | `supermovetime` | The ticks it goes on moving during a `SuperPause`, after the tick it is fired on. -1 moves it through every one. | `0` |
    /// | `pausemovetime` | The same, during a `Pause`. | `0` |
    ///
    /// ### Where it starts
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `offset` | Where it starts, as `x, y` from the place `postype` names, each cut to a whole number. x is forward of where the player faces, a negative y is up. | `0, 0` |
    /// | `postype` | What `offset` counts from: `p1` the player, `p2` its opponent (the player when it has none), `front` and `back` the screen's edges in front of the player and behind it, `left` and `right` the screen's edges, `none` the stage's middle. From `left`, `right` and `none`, x is to the right. Away from players, y counts from the floor. Written blank, or as another word, it leaves the controller out. | `p1` |
    ///
    /// ### Its actions
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `projanim` | The action it flies with, from the player's animations. An action the character doesn't have shows the action the player plays, from its start. | `0` |
    /// | `projhitanim` | The action it plays when it ends by its last hit. -1 makes it go at once. | `-1` |
    /// | `projremanim` | The action it plays when it ends at a bound or at its time. | `projhitanim` |
    /// | `projcancelanim` | The action it plays when it is cancelled. | `projremanim` |
    ///
    /// For a last action the character doesn't have, or the one it already plays, it goes on with
    /// the action it plays until that ends. A last action that never ends, or has no time, makes
    /// it go at once.
    ///
    /// ### Hits and clashes
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `projid` | Its number, for `ProjHit`, `ProjGuarded`, `ProjContact`, `ProjCancelTime` and `NumProjID`. A negative one is 0. | `0` |
    /// | `projhits` | How many hits it can give. After each but the last it stops for its `pausetime`. | `1` |
    /// | `projremove` | 1 ends it with its last hit. 0 keeps it flying, unable to hit. | `1` |
    /// | `projmisstime` | The ticks after each hit, once its pause is over, before it can hit again. | `0` |
    /// | `projpriority` | How strong it is against other projectiles. When two meet (their `Clsn2` boxes touch), one of higher priority than the other loses a point of priority, and any other loses a hit. Out of hits, it is cancelled; with hits left, it stops for its `pausetime`. | `1` |
    ///
    /// ### How it looks
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `projsprpriority` | Its sprite priority: higher is drawn in front. | `3` |
    /// | `projscale` | Its size, as `x, y`. With `proj.doscale` in the `[Size]` of the player that fires it, it is also scaled by that player's `xscale` and `yscale`, or a helper's `size.xscale` and `size.yscale`. | `1, 1` |
    /// | `projshadow` | Its shadow, as `red, green, blue`: 0 draws none, -1 draws one in the stage's shadow colour, and another colour draws one in that colour. | `0`: no shadow |
    /// | `ownpal` | 0 shows the root player's palette effects (`PalFX`) and remaps (`RemapPal`) as they change. 1 keeps its own: no palette effects, and the remaps the player had when it fired it. | `0` |
    /// | `remappal` | With `ownpal = 1`, the palette its sprites are drawn in, as `group, number`. -1 for the group keeps the player's remaps. | `-1, 0` |
    /// | `afterimage.time`, `afterimage.length`, and the other `afterimage.` keys | An after-image for the projectile, with the parameters of [AfterImage](../afterimage/), each with `afterimage.` before it. It ends with the projectile. | None |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Fireball]
    /// type = Projectile
    /// trigger1 = AnimElem = 3
    /// projid = 1000
    /// projanim = 1010
    /// projhitanim = 1015
    /// velocity = 5
    /// offset = 40, -60
    /// attr = S, SP
    /// damage = 60, 6
    /// animtype = Medium
    /// guardflag = MA
    /// hitflag = MAFD
    /// pausetime = 0, 12
    /// sparkxy = -10, 0
    /// hitsound = 5, 2
    /// guardsound = 6, 0
    /// ground.type = High
    /// ground.slidetime = 12
    /// ground.hittime = 14
    /// ground.velocity = -6
    /// air.velocity = -4, -3
    /// air.fall = 1
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// - `projremovetime` of -2 or less, `postype = none`, the three values of `projshadow` and
    ///   -1 for `supermovetime` and `pausemovetime` come from Ikemen-GO.
    /// - From `postype = left` or `right`, x is to the right whatever way the player faces, and
    ///   from `front`, `back`, `left` and `right`, y counts from the floor, as in Ikemen-GO.
    /// - A pause holds a projectile by its own `supermovetime` and `pausemovetime` alone,
    ///   whether or not it holds the player, as in Ikemen-GO.
    /// - In a clash, a projectile with hits left after it loses one goes on, as in Ikemen-GO.
    ///   With one hit each, as by default, this is what the documentation says.
    /// - A projectile that gives its last hit starts its last action and its `remvelocity` on
    ///   the next tick, without stopping for its `pausetime`.
    /// - While the player lies down, its projectiles can't hit, as in Ikemen-GO.
    Projectile {
        hit_definition: u32,
        projectile: u32,
    },
    /// Where its parameters are in [`CharacterStates`](crate::CharacterStates).
    ///
    /// # Reference
    ///
    /// - Names: `Helper`
    /// - Origin: 1.1
    /// - Support: partial
    ///
    /// Makes a helper: another player of the same character, which runs its own states next to
    /// the player that made it. The player that made it is its parent; the root player its
    /// family started from is its root. It stays in the fight until it runs
    /// [DestroySelf](../destroyself/) or the round ends.
    ///
    /// The helper gets a new `ID` and starts in `stateno`, which runs on the same tick. It has
    /// its parent's size, but for the `size.` keys written, and starts with nothing written in
    /// its clipboard. A normal helper runs no state -3 or -2, and state -1 only with `keyctrl`.
    /// Once the fight has as many helpers as `HelperMax` in `mugen.cfg` allows (56 in the stock
    /// one), a `Helper` makes none. `name` does nothing: the helper has no name of its own.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `helpertype` | `normal` or `player`. A normal helper can go off the screen, the camera doesn't follow it, and it pushes nobody. A `player` helper fights as a player does: it is kept on the screen, the camera follows it, it pushes, it runs states -3 and -2, and an opponent can take it as its nearest opponent. A word that starts with `proj` reads as `normal`. Written blank, or as another word, it leaves the controller out. | `normal` |
    /// | `name` | Does nothing. | — |
    /// | `id` | The helper's number, for `helper(id)`, `NumHelper(id)` and `IsHelper(id)`. Several helpers can share one. A negative one is 0. | `0` |
    /// | `stateno` | The state it starts in. A negative one is 0. | `0` |
    /// | `pos` | Where it starts, as `x, y` from the place `postype` names: x forward of the way that place faces, a negative y up. | `0, 0` |
    /// | `postype` | What `pos` counts from: `p1` the player, `p2` its opponent, `front` and `back` the screen's edges in front of the player and behind it, `left` and `right` the screen's edges, `none` the stage's middle. From `front` and `back`, x is forward of the player; from `left`, `right` and `none`, to the right. Away from players, y counts from the floor. Written blank, or as another word, it leaves the controller out. | `p1` |
    /// | `facing` | 1 makes it face the way its `postype` place faces, -1 the other way. From `left`, `right` and `none`, that place faces right; from `p2`, as the opponent; otherwise as the player. | `1` |
    /// | `keyctrl` | 1 lets it read its root's buttons and commands and run state -1. | `0` |
    /// | `ownpal` | 0 shows its parent's palette effects (`PalFX`) and remaps (`RemapPal`) as they change. 1 gives it palette effects and remaps of its own, which its parent's don't change. | `0` |
    /// | `remappal` | With `ownpal = 1`, the palette its sprites are drawn in, as `group, number`. -1 for the group keeps its parent's remaps. | `-1, 0` |
    /// | `supermovetime` | The ticks it goes on moving during a `SuperPause`. A negative number moves it through every one. | `0` |
    /// | `pausemovetime` | The same, during a `Pause`. | `0` |
    /// | `size.xscale`, `size.yscale` | How much its sprites are scaled. | The parent's |
    /// | `size.ground.back`, `size.ground.front`, `size.air.back`, `size.air.front`, `size.height` | Its width behind and in front of it, on the ground and in the air, and its height, as the `[Size]` of the constants say. | The parent's |
    /// | `size.proj.doscale` | 1 scales its projectiles by its `size.xscale` and `size.yscale`. | The parent's |
    /// | `size.head.pos`, `size.mid.pos`, `size.shadowoffset` | Where its head and middle are, and how far its shadow is moved, as the `[Size]` of the constants say. | The parent's |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Make the shadow]
    /// type = Helper
    /// trigger1 = Time = 0
    /// helpertype = normal
    /// name = "Shadow"
    /// id = 1000
    /// stateno = 1010
    /// pos = -20, 0
    /// postype = p1
    /// ownpal = 1
    /// supermovetime = 30
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// - `helpertype = player` works, as in Ikemen-GO, where the M.U.G.E.N 1.1 documentation
    ///   says it isn't supported.
    /// - From `postype` `front`, `back`, `left` and `right`, y counts from the floor, as in
    ///   Ikemen-GO, not from the player. `postype = none` comes from Ikemen-GO.
    /// - With `postype = p2` and no opponent, `pos` counts from the stage's middle at the floor,
    ///   facing right, as in Ikemen-GO.
    /// - A negative `stateno` or `id` reads as 0, as in Ikemen-GO.
    /// - `name` does nothing: the helper has no name of its own.
    Helper(u32),
    /// # Reference
    ///
    /// - Names: `DestroySelf`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Takes a helper out of the fight, at once: nothing after it in the state runs. The helper
    /// lets go of its targets, and of the players and explods bound to it. In a root player it
    /// does nothing, and the state goes on.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `recursive` | 1 takes the helper's own helpers with it, and theirs. Otherwise they stay, without a parent. | `0` |
    /// | `removeexplods` | 1 removes the helper's explods too, and with `recursive`, those of the helpers that go with it. Otherwise they stay, without an owner. | `0` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1010, Gone]
    /// type = DestroySelf
    /// trigger1 = AnimTime = 0
    /// removeexplods = 1
    /// ```
    DestroySelf(DestroySelfParameters),
    /// # Reference
    ///
    /// - Names: `BindToParent`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Holds a helper in place next to its parent. From the end of this tick, once everyone has
    /// moved, the helper is put at `pos` from its parent, on each tick for `time` ticks. It takes
    /// the place of anything that held the helper before. The bind ends when its parent leaves
    /// the fight. In a root player it does nothing. [BindToRoot](../bindtoroot/) holds a helper
    /// to its root instead.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `time` | The ticks the bind lasts. A negative time keeps it until something ends it, and 0 ends the one there is. | `1` |
    /// | `facing` | 1 keeps the helper facing the way its parent faces, -1 the other way. 0 leaves it facing its own way. | `0` |
    /// | `pos` | Where the helper is held, as `x, y` from its parent's axis: x forward of the way the parent faces, a negative y up. | `0, 0` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1020, Stay by my parent]
    /// type = BindToParent
    /// trigger1 = 1
    /// pos = 30, -50
    /// facing = 1
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// These follow Ikemen-GO, where the M.U.G.E.N 1.1 documentation says nothing: a negative
    /// `time` holds the helper until something ends the bind, and `time = 0` ends it.
    BindToParent(FamilyBindParameters),
    /// # Reference
    ///
    /// - Names: `BindToRoot`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Holds a helper in place next to its root: the root player its family started from. It
    /// works as [BindToParent](../bindtoparent/) does, with the root in place of the parent.
    /// From the end of this tick, once everyone has moved, the helper is put at `pos` from its
    /// root, on each tick for `time` ticks. It takes the place of anything that held the helper
    /// before. In a root player it does nothing.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `time` | The ticks the bind lasts. A negative time keeps it until something ends it, and 0 ends the one there is. | `1` |
    /// | `facing` | 1 keeps the helper facing the way its root faces, -1 the other way. 0 leaves it facing its own way. | `0` |
    /// | `pos` | Where the helper is held, as `x, y` from its root's axis: x forward of the way the root faces, a negative y up. | `0, 0` |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1030, Float over the root]
    /// type = BindToRoot
    /// trigger1 = 1
    /// time = -1
    /// pos = 0, -100
    /// facing = 1
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// These follow Ikemen-GO, where the M.U.G.E.N 1.1 documentation says nothing: a negative
    /// `time` holds the helper until something ends the bind, and `time = 0` ends it.
    BindToRoot(FamilyBindParameters),
    /// `ParentVarSet`.
    ///
    /// # Reference
    ///
    /// - Names: `ParentVarSet`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Sets one of the parent's variables, from a helper: an int variable (`var`) or a float
    /// one (`fvar`). The helper works out the variable's number and the value, so `var(1)` in
    /// `value` is the helper's own. It does nothing in a root player, once the parent has left
    /// the fight, for a number out of range, and for system variables (`sysvar`, `sysfvar`).
    /// [ParentVarAdd](../parentvaradd/) adds to the variable instead.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `v` | The number of the parent's int variable to set, 0 to 59. | Required, or `fv`, or a `var(…)` key |
    /// | `fv` | The number of the parent's float variable to set, 0 to 39. | Required, or `v`, or an `fvar(…)` key |
    /// | `value` | The value it is set to. An int variable takes it cut to a whole number. | Required with `v` or `fv` |
    /// | `var(…)`, `fvar(…)` | The other way to write it, without `value`: `var(5) = 10` sets the parent's `var(5)` to 10. | — |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1040, Tell the parent it hit]
    /// type = ParentVarSet
    /// trigger1 = MoveHit = 1
    /// v = 20
    /// value = 1
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// These follow Ikemen-GO, where the documentation allows one variable: with `value`, `fv`
    /// is the one set when both `v` and `fv` are written; without `value`, the first `var(…)` or
    /// `fvar(…)` key is.
    ParentVariableSet(VariableWrite),
    /// `ParentVarAdd`.
    ///
    /// # Reference
    ///
    /// - Names: `ParentVarAdd`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Adds to one of the parent's variables, from a helper: an int variable (`var`) or a float
    /// one (`fvar`). It works as [ParentVarSet](../parentvarset/) does, adding the value
    /// instead of setting it. The helper works out the variable's number and the value. It does
    /// nothing in a root player, once the parent has left the fight, for a number out of range,
    /// and for system variables (`sysvar`, `sysfvar`).
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `v` | The number of the parent's int variable to add to, 0 to 59. | Required, or `fv`, or a `var(…)` key |
    /// | `fv` | The number of the parent's float variable to add to, 0 to 39. | Required, or `v`, or an `fvar(…)` key |
    /// | `value` | The value added. An int variable takes it cut to a whole number. | Required with `v` or `fv` |
    /// | `var(…)`, `fvar(…)` | The other way to write it, without `value`: `var(5) = 1` adds 1 to the parent's `var(5)`. | — |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1040, Count the hits for the parent]
    /// type = ParentVarAdd
    /// trigger1 = MoveHit = 1
    /// v = 21
    /// value = 1
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// These follow Ikemen-GO, where the documentation allows one variable: with `value`, `fv`
    /// is the one added to when both `v` and `fv` are written; without `value`, the first
    /// `var(…)` or `fvar(…)` key is.
    ParentVariableAdd(VariableWrite),
    /// `DisplayToClipboard`: where its parameters are in [`CharacterStates`](crate::CharacterStates).
    ///
    /// # Reference
    ///
    /// - Names: `DisplayToClipboard`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Writes a text, with the values of expressions in it, to the player's clipboard, in place
    /// of what was there. It is a help for making characters: the debug display (Ctrl+D) shows
    /// the clipboard, when `mugen.cfg` allows the debug display. Each player and each helper has
    /// its own. [AppendToClipboard](../appendtoclipboard/) adds to the clipboard instead, and
    /// [ClearClipboard](../clearclipboard/) empties it.
    ///
    /// A clipboard keeps its last two lines. A line holds 80 characters; text past that goes on
    /// in a new line. A root player keeps its clipboard from round to round. The values in
    /// `params` are always worked out, even when the debug display isn't allowed, so an
    /// assignment in one (`:=`) always happens.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `text` | The text, between double quotes. `\n` starts a new line and `\t` moves on to the next tab stop, 4 characters apart; `\\` and `\"` write `\` and `"`. `%d` or `%i` writes the next value of `params` as an integer, and `%f`, `%e` or `%g` (or `%F`, `%E`, `%G`) as a float. `%%` writes `%`. Between `%` and the letter can come flags (`-`, `+`, a space, `#`, `0`), a width, and a precision after `.`, as in C's `printf`. At most 6 values. | Required: without it, or without quotes, the controller is left out |
    /// | `params` | The expressions whose values `text` writes, in order, one for each `%` of it that takes a value. A different number of them leaves the controller out. | None: each value written is 0 |
    ///
    /// A float given to `%d` is written as `%g` writes it, without the conversion's flags, width
    /// and precision. An integer given to `%f` is written as that number, with them.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -2, Show life and speed]
    /// type = DisplayToClipboard
    /// trigger1 = 1
    /// text = "Life: %d, speed: %.2f"
    /// params = Life, Vel X
    /// ignorehitpause = 1
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// - The clipboard keeps two lines, as Ikemen-GO's does by default, and a line holds 80
    ///   characters.
    /// - These follow Ikemen-GO: `%u` reads as `%d`, and a length letter (`h`, `l` or `L`)
    ///   before the conversion letter changes nothing. A `%` followed by a letter none of these
    ///   is written as it stands, and takes no value.
    DisplayToClipboard(u32),
    /// `AppendToClipboard`: where its parameters are in [`CharacterStates`](crate::CharacterStates).
    ///
    /// # Reference
    ///
    /// - Names: `AppendToClipboard`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Adds a text, with the values of expressions in it, to the player's clipboard, after what
    /// is there. The text goes on from where the last one ended, on the same line: start it with
    /// `\n` to put it on a new line. It reads `text` and `params` as
    /// [DisplayToClipboard](../displaytoclipboard/) does, and the debug display (Ctrl+D) shows
    /// the clipboard the same way. Its values are always worked out.
    ///
    /// ## Parameters
    ///
    /// | Parameter | What it does | Default |
    /// |---|---|---|
    /// | `text` | The text, between double quotes, written as for `DisplayToClipboard`: `%d` and `%f` write the values of `params`, `\n` starts a new line. At most 6 values. | Required: without it, or without quotes, the controller is left out |
    /// | `params` | The expressions whose values `text` writes, in order, one for each `%` of it that takes a value. A different number of them leaves the controller out. | None: each value written is 0 |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -2, Add the power]
    /// type = AppendToClipboard
    /// trigger1 = 1
    /// text = "\nPower: %d"
    /// params = Power
    /// ignorehitpause = 1
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// The text goes on from where the last one ended, on the same line, as in Ikemen-GO. The
    /// M.U.G.E.N 1.1 documentation puts it on a new line.
    AppendToClipboard(u32),
    /// # Reference
    ///
    /// - Names: `ClearClipboard`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Empties the player's clipboard: the text that
    /// [DisplayToClipboard](../displaytoclipboard/) and
    /// [AppendToClipboard](../appendtoclipboard/) write for the debug display. It has no
    /// parameters.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 0, Start again]
    /// type = ClearClipboard
    /// trigger1 = Time = 0
    /// ```
    ClearClipboard,
    /// # Reference
    ///
    /// - Names: `Null`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Does nothing. Its triggers are still worked out, so an assignment in one
    /// (`var(10) := Life`) still happens. Changing a controller's type to `Null` turns it off
    /// and keeps its text.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -2, Remember the life]
    /// type = Null
    /// trigger1 = var(10) := Life
    /// ```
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
