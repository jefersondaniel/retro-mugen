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
