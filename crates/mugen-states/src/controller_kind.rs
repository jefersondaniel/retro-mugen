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
