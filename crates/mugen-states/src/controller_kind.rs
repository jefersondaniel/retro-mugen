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
