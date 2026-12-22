//! [`Trigger`]: what an expression can ask about a player or the game, and the unit of
//! each answer.

use crate::{truncate, ConstKey, HitAttributes, HitVarKey, IntegerRange, StoredValue, Value};

/// What a position, velocity, distance or size is converted to when it is read.
///
/// A fight stores game units. An expression is written in the coordinates of whoever's
/// state is running, so [`Unit::convert`] converts every answer in one place, and nothing
/// else in the evaluator knows about scale.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Unit {
    /// A count, a time, a flag or anything else that means the same at any size.
    None,
    /// A length, as a float.
    Local,
    /// A length cut toward zero to a whole number.
    ///
    /// Also the unit of the `Const(...)` sizes a character's file writes as whole numbers
    /// (`size.ground.back` and the like). Follows Ikemen-GO, which answers each of them as the
    /// stored length times the owner's scale over the asker's, as a float with no rounding;
    /// the docs mark them int, and our triggers answer them as one, so the converted length is
    /// cut toward zero as here. Read by its own character, the answer is what the file wrote.
    LocalTruncated,
}

/// A horizontal or vertical part, or `Z`, a depth into the screen.
///
/// The docs give only X and Y. Follows Ikemen-GO: every character can read `Z`, of every
/// trigger that takes a part of a place, a speed or a distance on the stage (`Pos Z`, `Vel Z`,
/// `P2Dist Z` and the like), and no other letter. What is read of the screen has a
/// [`ScreenAxis`]. A depth is a length, read in the asker's coordinates as the other two are
/// ([`Trigger::unit`]); what each answers is the fight's to say.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Axis {
    X,
    Y,
    Z,
}

/// A horizontal or vertical part on the flat screen, of `ScreenPos` and `CameraPos`: no depth.
/// Follows Ikemen-GO and the docs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ScreenAxis {
    X,
    Y,
}

/// `StateType = S`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum StateType {
    Standing,
    Crouching,
    Air,
    LyingDown,
}

/// `MoveType = A`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum MoveType {
    Idle,
    Attack,
    BeingHit,
}

/// `TeamMode = single`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TeamMode {
    Single,
    Simultaneous,
    Turns,
}

/// Whose name `Name = "..."` and its family compare.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum NameOwner {
    Player,
    Opponent,
    Partner,
    OpponentPartner,
    Author,
}

/// What `StageVar(...)` compares.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum StageKey {
    Name,
    DisplayName,
    Author,
}

/// How a projectile touched something, for `ProjHit`, `ProjGuarded` and `ProjContact`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ProjectileContact {
    Hit,
    Guarded,
    Either,
}

/// One thing an expression can read. Those with an argument written in an expression
/// (`Var(1)`) take it through [`Node::Read`](crate::Node); those written with fixed values
/// (`StateType = S`) carry them, so the tree builder only hands on what is already known.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Trigger {
    /// # Reference
    ///
    /// - Names: `AILevel`
    /// - Origin: 1.1
    /// - Support: partial
    ///
    /// The level the computer plays a player at, from 1 (easiest) to 8 (hardest), or 0. It answers an
    /// int, and a helper answers what its root does.
    ///
    /// A character's own computer code, the AI written in its files, never runs here: the engine's
    /// [computer player](../../engine/computer-players/) plays instead. So `AILevel` answers 0 wherever
    /// it would start that code. It answers the true level, 0 for a player a person plays, only in a
    /// controller that asks it of an enemy, through `enemy` or `enemynear`, as a character does to pick
    /// a screen or keep a score against the computer. In such a controller every `AILevel` answers the
    /// truth, in its triggers and its parameters, the player's own included.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -3, Fighting the computer]
    /// type = VarSet
    /// trigger1 = enemynear, AILevel > 0
    /// var(20) = 1
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// M.U.G.E.N 1.1, and Ikemen-GO, answer the level wherever `AILevel` is asked. Here it is 0 except
    /// in a controller that asks it of an enemy, so a character's own AI code never starts.
    AiLevel,
    /// # Reference
    ///
    /// - Names: `Alive`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// 1 while the player can still fight, 0 once it has been knocked out. It answers an int.
    ///
    /// A player is knocked out when its life reaches 0, a helper too, and it stays so for the rest of
    /// the round. `AssertSpecial`'s `NoKO`, a demo fight and training keep everyone standing, and there
    /// it stays 1.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -2, Knocked out]
    /// type = VarSet
    /// trigger1 = !Alive
    /// var(5) = 0
    /// ```
    Alive,
    /// # Reference
    ///
    /// - Names: `Anim`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The number of the action the player plays. It answers an int.
    ///
    /// It is the number however the action was chosen: by a state's `anim`, by `ChangeAnim`, or by
    /// `ChangeAnim2`, which plays an action of the character whose states the player runs.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 200, Back to standing]
    /// type = ChangeState
    /// trigger1 = Anim = 200 && AnimTime = 0
    /// value = 0
    /// ctrl = 1
    /// ```
    Animation,
    /// # Reference
    ///
    /// - Names: `AnimElemNo`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The number of the element of the player's action that shows a given number of ticks from now.
    /// Elements count from 1. It answers an int.
    ///
    /// 0 asks about now, a positive time about the future and a negative one about the past. Forward,
    /// past the action's last element, it goes on round the loop for as long as it takes, and stops on
    /// a last element timed -1. Back, from within the looping part, it goes round the loop backward.
    /// A time before the action started answers bottom, the error value.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | time | An expression: the ticks from now, negative for the past. A float is cut toward zero. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 220, Slide on the second element]
    /// type = VelSet
    /// trigger1 = AnimElemNo(0) = 2
    /// x = 3
    /// ```
    AnimationElementNumber,
    /// # Reference
    ///
    /// - Names: `AnimElemTime`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The ticks since an element of the action the player plays started: 0 on the tick it
    /// starts, negative before it, positive after. Elements count from 1. It answers an int.
    ///
    /// For an element the action doesn't have, it answers bottom, the error value. A comparison
    /// counts bottom as 0, so `AnimElemTime(4) = 0` is true when the action has no fourth
    /// element; an interval test, `AnimElemTime(4) = [0, 5]`, stays bottom, which is false. After the action loops, the time goes on from where the loop
    /// starts, so `AnimElemTime(1) = 0` isn't true again on the tick it loops: use
    /// `AnimElemTime(1) = 0 || AnimTime = 0` for that.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | element | An expression: the number of the element, from 1. A float is cut toward zero. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 210, Sound on the third element]
    /// type = PlaySnd
    /// trigger1 = AnimElemTime(3) = 0
    /// value = 0, 1
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// The documentation says a line that compares bottom never triggers. Here a comparison
    /// counts bottom as 0, as in Ikemen-GO, so `AnimElemTime(4) = 0` is true on every tick of an
    /// action with three elements.
    AnimationElementTime,
    /// # Reference
    ///
    /// - Names: `AnimExist`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// 1 when the player's character has an action of the given number, else 0. It answers an int.
    ///
    /// It looks among the actions of the character whose action the player plays. In another player's
    /// states, playing that player's actions, it looks among them, as in Ikemen-GO; the documentation
    /// leaves that case open. [SelfAnimExist](../selfanimexist/) always looks among the player's own.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | action | An expression: the action's number. A float is cut toward zero. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 200, Its own action when it has one]
    /// type = ChangeAnim
    /// trigger1 = Time = 0 && AnimExist(201)
    /// value = 201
    /// ```
    AnimationExists,
    /// # Reference
    ///
    /// - Names: `AnimTime`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How far the player's action is from its end, in ticks: below 0 while it plays, 0 when it reaches
    /// its end. It answers an int.
    ///
    /// It is the time the action has played less its length, its elements' times added. When the
    /// action loops, the time starts again from where the loop starts, so it goes below 0 again. An
    /// action that ends on an element timed -1 never ends, and there it is above 0.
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
    AnimationTime,
    /// # Reference
    ///
    /// - Names: `BackEdge`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The x position, on the stage, of the edge of the screen behind the player. It answers a float, a
    /// length in the coordinates of whoever asks.
    ///
    /// The stage's x grows to the right. It is `LeftEdge` for a player that faces right and
    /// `RightEdge` for one that faces left.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -2, Near the back of the screen]
    /// type = VarSet
    /// trigger1 = Facing * (Pos X + CameraPos X - BackEdge) < 40
    /// var(3) = 1
    /// ```
    BackEdge,
    /// # Reference
    ///
    /// - Names: `BackEdgeBodyDist`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How far the back of the player's body is from the edge of the screen behind it. It answers an
    /// int, a length in the coordinates of whoever asks, cut toward zero.
    ///
    /// It is [BackEdgeDist](../backedgedist/) less the back `edge` width a `Width` controller gives the
    /// player on this tick, and a little more in the air or lying down, as M.U.G.E.N measures it.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -1, Roll out of the corner]
    /// type = ChangeState
    /// trigger1 = command = "back" && BackEdgeBodyDist < 30 && Ctrl
    /// value = 710
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// The documentation says it answers a float. As in Ikemen-GO, it answers an int, cut toward zero.
    BackEdgeBodyDistance,
    /// # Reference
    ///
    /// - Names: `BackEdgeDist`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How far the player's axis is from the edge of the screen behind it. It answers an int, a length
    /// in the coordinates of whoever asks, cut toward zero.
    ///
    /// The edge is as far as a player can go on that side: the screen's edge less the stage's
    /// `screenleft` or `screenright`.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -2, Cornered]
    /// type = VarSet
    /// trigger1 = BackEdgeDist < 30
    /// var(4) = 1
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// The documentation says it answers a float. As in Ikemen-GO, it answers an int, cut toward zero.
    BackEdgeDistance,
    /// # Reference
    ///
    /// - Names: `BottomEdge`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The y position, on the stage, of the bottom edge of the screen. It answers a float, a length in
    /// the coordinates of whoever asks.
    ///
    /// The stage's y is 0 on the ground and below 0 above it. It is `TopEdge` plus the height the
    /// screen shows at the camera's zoom.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Fallen off the screen]
    /// type = DestroySelf
    /// trigger1 = Pos Y > BottomEdge + 20
    /// ```
    BottomEdge,
    /// # Reference
    ///
    /// - Names: `CameraPos`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Where the camera is on the stage, across or up and down. It answers a float, a length in the
    /// coordinates of whoever asks.
    ///
    /// `CameraPos X` grows as the camera moves right, and `CameraPos Y` gets smaller as it moves up.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | component | `X` or `Y`, after a space: `CameraPos X`. Any other letter doesn't load. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -2, Camera left of the centre]
    /// type = VarSet
    /// trigger1 = CameraPos X < 0
    /// var(6) = 1
    /// ```
    CameraPosition(ScreenAxis),
    /// # Reference
    ///
    /// - Names: `CameraZoom`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The camera's zoom: 1 at the stage's normal size, above 1 closer in, below 1 further out. It
    /// answers a float.
    ///
    /// A stage zooms within its `zoomin` and `zoomout`; on one that sets neither, it stays 1.
    /// [GameWidth](../gamewidth/) and [GameHeight](../gameheight/) grow as the camera draws back.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -2, Camera drawn back]
    /// type = VarSet
    /// trigger1 = CameraZoom < 1
    /// var(7) = 1
    /// ```
    CameraZoom,
    /// # Reference
    ///
    /// - Names: `CanRecover`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// 1 when the player, falling from a hit, can recover now, else 0. It answers an int.
    ///
    /// It turns 1 once the fall has gone on for the hit's `fall.recovertime`, if its `fall.recover`
    /// lets the player recover. When the player isn't falling, it tells nothing useful.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -1, Recover in the air]
    /// type = ChangeState
    /// trigger1 = CanRecover && command = "recovery"
    /// trigger1 = StateNo = 5050
    /// value = 5210
    /// ```
    CanRecover,
    /// `AILevel` where it is asked to tell what kind of fight this is, and so answers with the
    /// level the computer plays the player at, 0 for a person's. [`Self::AiLevel`]
    /// is the same word anywhere else, where it would start a character's own computer player
    /// and answers 0. Which one a text reads as is [`Names::tell_who_plays`]'s to say.
    ///
    /// [`Names::tell_who_plays`]: crate::Names::tell_who_plays
    ComputerLevel,
    /// # Reference
    ///
    /// - Names: `Const`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// One of the constants of the player's character, such as its life or its walking speed. It
    /// answers an int or a float, as the key says.
    ///
    /// The keys are the values of the `[Data]`, `[Size]`, `[Velocity]` and `[Movement]` sections of the
    /// character's constants. [Const keys](../const-keys/) lists them, with what each answers. A key is
    /// written in any case, and one that isn't on the list doesn't load. A length or a speed comes back
    /// in the coordinates of whoever asks; the lengths of `[Size]` come back as whole numbers, cut
    /// toward zero. A helper answers its own size, which its `Helper` controller can set.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | key | One of the [Const keys](../const-keys/), written as it is, not an expression: `Const(size.height)`. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 20, Walk forward]
    /// type = VelSet
    /// trigger1 = command = "holdfwd"
    /// x = Const(velocity.walk.fwd.x)
    /// ```
    Const(ConstKey),
    /// # Reference
    ///
    /// - Names: `Const240p`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// A length written for a game 320 wide, in the coordinates of whoever asks. It answers a float.
    ///
    /// The value is scaled by the ratio of the widths: `Const240p(3)` is 3 for a character made at
    /// `320,240`, 6 for one made at `640,480` and 12 for one made at `1280,720`. Shared states use it
    /// so one number fits characters of every size. [Const480p](../const480p/) and
    /// [Const720p](../const720p/) do the same for lengths written for 640 and 1280 wide.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | value | An expression: the length, in units of a game 320 wide. Bottom answers bottom. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 5000, Pushed back]
    /// type = PosAdd
    /// trigger1 = Time = 0
    /// x = Const240p(-3)
    /// ```
    Const240p,
    /// # Reference
    ///
    /// - Names: `Const480p`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// A length written for a game 640 wide, in the coordinates of whoever asks. It answers a float.
    ///
    /// The value is scaled by the ratio of the widths: `Const480p(6)` is 3 for a character made at
    /// `320,240`, 6 for one made at `640,480` and 12 for one made at `1280,720`. [Const240p](../const240p/)
    /// and [Const720p](../const720p/) do the same for lengths written for 320 and 1280 wide.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | value | An expression: the length, in units of a game 640 wide. Bottom answers bottom. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 5000, Pushed back]
    /// type = PosAdd
    /// trigger1 = Time = 0
    /// x = Const480p(-6)
    /// ```
    Const480p,
    /// # Reference
    ///
    /// - Names: `Const720p`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// A length written for a game 1280 wide, in the coordinates of whoever asks. It answers a float.
    ///
    /// The value is scaled by the ratio of the widths: `Const720p(12)` is 3 for a character made at
    /// `320,240`, 6 for one made at `640,480` and 12 for one made at `1280,720`. [Const240p](../const240p/)
    /// and [Const480p](../const480p/) do the same for lengths written for 320 and 640 wide.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | value | An expression: the length, in units of a game 1280 wide. Bottom answers bottom. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 5000, Pushed back]
    /// type = PosAdd
    /// trigger1 = Time = 0
    /// x = Const720p(-12)
    /// ```
    Const720p,
    /// # Reference
    ///
    /// - Names: `Ctrl`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// 1 when the player has control, so its commands can start moves, else 0. It answers an int.
    ///
    /// A state's `ctrl`, `CtrlSet` and `ChangeState`'s `ctrl` give or take it. Being hit takes it, and
    /// the round gives it as the fight starts and takes it as the round ends.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -1, Punch]
    /// type = ChangeState
    /// trigger1 = command = "x" && Ctrl
    /// trigger1 = StateType = S
    /// value = 200
    /// ```
    Control,
    /// # Reference
    ///
    /// - Names: `DrawGame`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// 1 once the round has ended in a draw, else 0. It answers an int.
    ///
    /// A draw is a round no side wins, as when both sides are knocked out on the same tick. It is 0
    /// while the round goes on. A helper answers what its root does.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 181, Draw pose]
    /// type = ChangeAnim
    /// trigger1 = DrawGame && Time = 0
    /// value = 182
    /// ```
    DrawGame,
    /// # Reference
    ///
    /// - Names: `Facing`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// 1 when the player faces right, -1 when it faces left. It answers an int.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 200, Facing left]
    /// type = VarSet
    /// trigger1 = Facing = -1
    /// var(8) = 1
    /// ```
    Facing,
    /// # Reference
    ///
    /// - Names: `FrontEdge`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The x position, on the stage, of the edge of the screen in front of the player. It answers a
    /// float, a length in the coordinates of whoever asks.
    ///
    /// The stage's x grows to the right. It is `RightEdge` for a player that faces right and
    /// `LeftEdge` for one that faces left.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -2, Near the front of the screen]
    /// type = VarSet
    /// trigger1 = Facing * (FrontEdge - Pos X - CameraPos X) < 40
    /// var(3) = 1
    /// ```
    FrontEdge,
    /// # Reference
    ///
    /// - Names: `FrontEdgeBodyDist`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How far the front of the player's body is from the edge of the screen in front of it. It
    /// answers an int, a length in the coordinates of whoever asks, cut toward zero.
    ///
    /// It is [FrontEdgeDist](../frontedgedist/) less the front `edge` width a `Width` controller gives
    /// the player on this tick, and a little more in the air or lying down, as M.U.G.E.N measures it.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Stop at the screen's edge]
    /// type = VelSet
    /// trigger1 = FrontEdgeBodyDist < 10
    /// x = 0
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// The documentation says it answers a float. As in Ikemen-GO, it answers an int, cut toward zero.
    FrontEdgeBodyDistance,
    /// # Reference
    ///
    /// - Names: `FrontEdgeDist`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How far the player's axis is from the edge of the screen in front of it. It answers an int, a
    /// length in the coordinates of whoever asks, cut toward zero.
    ///
    /// The edge is as far as a player can go on that side: the screen's edge less the stage's
    /// `screenleft` or `screenright`.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -2, Opponent's corner ahead]
    /// type = VarSet
    /// trigger1 = FrontEdgeDist < 30
    /// var(4) = 1
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// The documentation says it answers a float. As in Ikemen-GO, it answers an int, cut toward zero.
    FrontEdgeDistance,
    /// # Reference
    ///
    /// - Names: `FVar`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// One of the player's float variables. It answers a float.
    ///
    /// A player has 40 of them, numbered 0 to 39. `VarSet` with `fv`, and `FVar(n) := value` in an
    /// expression, set them.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | number | An expression: the variable's number, 0 to 39. A float is cut toward zero. Any other number answers bottom, the error value. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -2, Charged]
    /// type = VarSet
    /// trigger1 = FVar(5) >= 1.5
    /// var(9) = 1
    /// ```
    FloatVariable,
    /// # Reference
    ///
    /// - Names: `GameHeight`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How tall the part of the stage the camera shows is. It answers a float, a length in the
    /// coordinates of whoever asks.
    ///
    /// It is the height of the game's screen divided by the camera's zoom
    /// ([CameraZoom](../camerazoom/)), so it doubles when the camera draws back to a zoom of 0.5.
    /// `ScreenHeight` stays the same whatever the zoom.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -2, In the top half of the screen]
    /// type = VarSet
    /// trigger1 = ScreenPos Y < GameHeight / 2
    /// var(10) = 1
    /// ```
    GameHeight,
    /// # Reference
    ///
    /// - Names: `GameTime`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The ticks the match has run so far: 0 on its first tick, one more on each tick after. It answers
    /// an int.
    ///
    /// It goes on through the rounds and doesn't start over until the next match. Ticks that slow
    /// motion holds back count too.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -2, Every 27 ticks]
    /// type = PlaySnd
    /// trigger1 = (GameTime % 27) = 0
    /// value = 0, 1
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// The documentation counts the ticks of the whole game. Here the count starts at 0 with each match.
    GameTime,
    /// # Reference
    ///
    /// - Names: `GameWidth`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How wide the part of the stage the camera shows is. It answers a float, a length in the
    /// coordinates of whoever asks.
    ///
    /// It is the width of the game's screen divided by the camera's zoom
    /// ([CameraZoom](../camerazoom/)), so it doubles when the camera draws back to a zoom of 0.5.
    /// `ScreenWidth` stays the same whatever the zoom.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -2, In the right half of the screen]
    /// type = VarSet
    /// trigger1 = ScreenPos X >= GameWidth / 2
    /// var(10) = 1
    /// ```
    GameWidth,
    /// # Reference
    ///
    /// - Names: `HitCount`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How many hits the player's attacks have landed since it entered its state. It answers an int.
    ///
    /// On each tick its `HitDef` hits, it goes up by that `HitDef`'s `numhits`, once however many
    /// players it hits; `UniqHitCount` counts each of them. `HitAdd` adds to it too. It goes back to 0
    /// when the player changes state, unless the new state's `hitcountpersist` keeps it.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 200, Cancel after two hits]
    /// type = ChangeState
    /// trigger1 = HitCount >= 2 && command = "x"
    /// value = 210
    /// ```
    HitCount,
    /// # Reference
    ///
    /// - Names: `HitFall`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// 1 when the last hit makes the player fall, else 0. It answers an int.
    ///
    /// It is the hit's `fall`, and a knockout makes it 1 too. Once the player is no longer being hit,
    /// it goes back to 0.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 5000, Fall down]
    /// type = ChangeState
    /// trigger1 = HitOver && HitFall
    /// value = 5050
    /// ```
    HitFall,
    /// # Reference
    ///
    /// - Names: `HitOver`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// 1 when the player's hit time has run out, else 0. It answers an int.
    ///
    /// The hit time comes from the hit, its `ground.hittime` or `air.hittime`, or the guard's. Once the
    /// player has stopped shaking, it counts down a tick at a time while the player is being hit, and
    /// `HitOver` turns 1 when it goes below 0. It is 1 before any hit.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 5000, Back to standing]
    /// type = ChangeState
    /// trigger1 = HitOver
    /// value = 0
    /// ctrl = 1
    /// ```
    HitOver,
    /// # Reference
    ///
    /// - Names: `HitPauseTime`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How many more ticks the player stays frozen in the pause its own attack earned when it landed,
    /// 0 when it isn't in one. It answers an int.
    ///
    /// The pause is the first value of the `HitDef`'s `pausetime`, or of its `guard.pausetime` when the
    /// hit is guarded. Being hit ends it. Only a controller with `ignorehitpause` runs during the pause,
    /// so most code reads 0.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 200, Cancel during the hit pause]
    /// type = ChangeState
    /// trigger1 = HitPauseTime > 0 && command = "x"
    /// value = 210
    /// ignorehitpause = 1
    /// ```
    HitPauseTime,
    /// # Reference
    ///
    /// - Names: `HitShakeOver`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// 1 when the player has stopped shaking from the last hit, else 0. It answers an int.
    ///
    /// The shake lasts the hit's second `pausetime` value, or its `guard.pausetime` one, and counts
    /// down a tick at a time while the player is being hit. It is 1 before any hit.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 5000, Still shaking]
    /// type = VarSet
    /// trigger1 = !HitShakeOver
    /// var(11) = 1
    /// ```
    HitShakeOver,
    /// # Reference
    ///
    /// - Names: `GetHitVar`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// What the last hit the player took did, by a key: its damage, its times, its speeds and more. It
    /// answers an int or a float, as the key says.
    ///
    /// [GetHitVar keys](../gethitvar-keys/) lists the keys and what each answers. A key is written in
    /// any case, and one that isn't on the list doesn't load. A length or a speed comes back in the
    /// coordinates of whoever asks. The values stay after the hit, until the next one, though some go
    /// back to their start once the player is no longer being hit.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | key | One of the [GetHitVar keys](../gethitvar-keys/), written as it is, not an expression: `GetHitVar(hittime)`. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 5000, Hit low]
    /// type = ChangeAnim
    /// trigger1 = Time = 0 && GetHitVar(type) = 2
    /// value = 5010
    /// ```
    HitVariable(HitVarKey),
    /// # Reference
    ///
    /// - Names: `HitVel`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The speed the last hit gave the player, across or up and down, in units a tick. It answers a
    /// float, a length in the coordinates of whoever asks.
    ///
    /// The signs are the ones `HitVelSet` gives the player's speed: a negative `HitVel X` moves the
    /// player backward, away from where it faces, and a negative `HitVel Y` moves it up. `HitVel Z` is
    /// always 0, as the fight has no depth.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | component | `X`, `Y` or `Z`, after a space: `HitVel X`. Any other letter doesn't load. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 5000, Knocked back hard]
    /// type = VarSet
    /// trigger1 = HitVel X < -5
    /// var(12) = 1
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// The documentation says a positive `HitVel X` moves the player backward and a positive
    /// `HitVel Y` moves it up. Here, as in Ikemen-GO, the signs are those the speed is set with, so
    /// negative X is backward and negative Y is up. `Z`, which the documentation doesn't have, follows
    /// Ikemen-GO.
    HitVelocity(Axis),
    Id,
    InGuardDistance,
    /// `IsHelper` with no ID: whether the player is any helper.
    IsHelper,
    /// `IsHelper(id)`: whether the player is a helper with that ID, 0 among them.
    IsHelperWithId,
    IsHomeTeam,
    LeftEdge,
    Life,
    LifeMaximum,
    Lose,
    LoseKo,
    LoseTime,
    MatchNumber,
    MatchOver,
    MoveContact,
    MoveGuarded,
    MoveHit,
    MoveReversed,
    MoveType {
        value: MoveType,
        negated: bool,
    },
    Name {
        owner: NameOwner,
        text: u16,
        negated: bool,
    },
    EnemyCount,
    ExplodCount,
    HelperCount,
    PartnerCount,
    ProjectileCount,
    ProjectileCountById,
    TargetCount,
    OpponentBodyDistance(Axis),
    OpponentDistance(Axis),
    OpponentLife,
    OpponentMoveType {
        value: MoveType,
        negated: bool,
    },
    OpponentStateNumber,
    OpponentStateType {
        value: StateType,
        negated: bool,
    },
    PaletteNumber,
    ParentDistance(Axis),
    PlayerIdExists,
    Position(Axis),
    Power,
    PowerMaximum,
    PreviousStateNumber,
    ProjectileCancelTime,
    ProjectileContact {
        contact: ProjectileContact,
        id: i32,
        expected: bool,
        time: IntegerRange,
    },
    ProjectileContactTime(ProjectileContact),
    Random,
    RightEdge,
    RootDistance(Axis),
    RoundNumber,
    RoundsExisted,
    RoundState,
    ScreenHeight,
    ScreenPosition(ScreenAxis),
    ScreenWidth,
    SelfAnimationExists,
    StageVariable {
        key: StageKey,
        text: u16,
        negated: bool,
    },
    /// `StandBy`, which the docs don't list: 1 while the player is out of play on standby, else
    /// 0. Follows Ikemen-GO, where a tag partner taken out of play is on standby. Nothing in 1.1
    /// content can put a player there, so it reads 0 unless a fight sets
    /// [`cell::STANDBY`](crate::cell::STANDBY).
    Standby,
    StateNumber,
    StateType {
        value: StateType,
        negated: bool,
    },
    SystemFloatVariable,
    SystemVariable,
    TeamMode {
        value: TeamMode,
        negated: bool,
    },
    TeamSide,
    TicksPerSecond,
    Time,
    TimeModulo {
        divisor: i32,
        remainder: IntegerRange,
    },
    TopEdge,
    UniqueHitCount,
    Variable,
    Velocity(Axis),
    Win,
    WinKo,
    WinPerfect,
    WinTime,
    AnimationElement {
        element: i32,
        time: IntegerRange,
    },
    Command {
        index: u16,
        negated: bool,
    },
    HitDefinitionAttribute {
        attributes: HitAttributes,
        negated: bool,
    },
}

impl Unit {
    /// A stored answer in the coordinates of whoever's state is running, worth `scale` game
    /// units each. This is the only place that converts. Whatever is stored, what comes out
    /// is 32-bit, and the kind [`ValueType`] promises.
    ///
    /// A length is divided by `scale` in double precision and narrowed to 32 bits once, which
    /// gives Ikemen-GO's answer, the length in the asker's coordinates as a 32-bit float, and
    /// gives a player reading its own length exactly what was stored. An answer that isn't a
    /// number is bottom, as in Ikemen-GO. One that answers as an int but is stored as a float is
    /// narrowed to 32 bits, then cut toward zero.
    #[inline]
    pub fn convert(self, stored: StoredValue, scale: f64, answers_as: ValueType) -> Value {
        let stored = match stored {
            StoredValue::Bottom => return Value::Bottom,
            StoredValue::Int(value) if self == Self::None => return as_kind(Value::Int(value), answers_as),
            StoredValue::Int(value) => f64::from(value),
            StoredValue::Float(value) => value,
        };
        let answer = match self {
            Self::None => Value::float_result(stored as f32),
            Self::Local => Value::float_result((stored / scale) as f32),
            Self::LocalTruncated => as_kind(Value::float_result((stored / scale) as f32), ValueType::Int),
        };
        as_kind(answer, answers_as)
    }
}

/// `value` as `kind`: a float that answers as an int is cut toward zero.
#[inline(always)]
fn as_kind(value: Value, kind: ValueType) -> Value {
    match (value, kind) {
        (Value::Float(value), ValueType::Int) => Value::Int(truncate(value)),
        (Value::Int(value), ValueType::Float) => Value::Float(value as f32),
        (value, _) => value,
    }
}

/// What a trigger answers as, or bottom, which works as 0 in either.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ValueType {
    Int,
    Float,
}

impl Trigger {
    /// What it answers as.
    pub fn value_type(self) -> ValueType {
        match self {
            Self::Position(_)
            | Self::Velocity(_)
            | Self::ScreenPosition(_)
            | Self::CameraPosition(_)
            | Self::OpponentDistance(_)
            | Self::OpponentBodyDistance(_)
            | Self::ParentDistance(_)
            | Self::RootDistance(_)
            | Self::HitVelocity(_)
            | Self::LeftEdge
            | Self::RightEdge
            | Self::FrontEdge
            | Self::BackEdge
            | Self::TopEdge
            | Self::BottomEdge
            | Self::GameWidth
            | Self::GameHeight
            | Self::ScreenWidth
            | Self::ScreenHeight
            | Self::CameraZoom
            | Self::Const240p
            | Self::Const480p
            | Self::Const720p
            | Self::FloatVariable
            | Self::SystemFloatVariable => ValueType::Float,
            Self::Const(key) => match key.info().unit {
                Unit::Local => ValueType::Float,
                Unit::None if key.info().is_float => ValueType::Float,
                _ => ValueType::Int,
            },
            Self::HitVariable(key) => key.value_type(),
            _ => ValueType::Int,
        }
    }

    /// Whether what it answers can change anything or depends on when it is asked. Only
    /// `Random` does: each answer moves the generator on.
    pub(crate) fn is_pure(self) -> bool {
        self != Self::Random
    }

    /// The unit of its answer.
    pub fn unit(self) -> Unit {
        match self {
            // A depth is a length like the other parts, as Ikemen-GO answers `Pos Z`: in the
            // asker's coordinates.
            Self::Position(_)
            | Self::Velocity(_)
            | Self::ScreenPosition(_)
            | Self::CameraPosition(_)
            | Self::OpponentDistance(_)
            | Self::OpponentBodyDistance(_)
            | Self::ParentDistance(_)
            | Self::RootDistance(_)
            | Self::LeftEdge
            | Self::RightEdge
            | Self::FrontEdge
            | Self::BackEdge
            | Self::TopEdge
            | Self::BottomEdge
            | Self::GameWidth
            | Self::GameHeight
            | Self::ScreenWidth
            | Self::ScreenHeight
            | Self::Const240p
            | Self::Const480p
            | Self::Const720p => Unit::Local,
            Self::FrontEdgeDistance
            | Self::BackEdgeDistance
            | Self::FrontEdgeBodyDistance
            | Self::BackEdgeBodyDistance => Unit::LocalTruncated,
            Self::Const(key) => key.info().unit,
            Self::HitVariable(key) => key.unit(),
            // Follows Ikemen-GO: a length as any other, whatever the game's size.
            Self::HitVelocity(_) => Unit::Local,
            _ => Unit::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_velocity_reads_in_the_coordinates_of_whoever_asks() {
        assert_eq!(Trigger::HitVelocity(Axis::X).unit(), Unit::Local);
        assert_eq!(Trigger::HitVelocity(Axis::Y).unit(), Unit::Local);
    }

    /// Game units per unit of a `localcoord` 427 wide, in a game 1280 wide: not a power of two.
    const WIDE_SCALE: f64 = 1280.0 / 427.0;

    #[test]
    fn a_length_reads_in_the_askers_coordinates_and_its_own_exactly() {
        let local = |stored: f64, scale: f64| Unit::Local.convert(StoredValue::Float(stored), scale, ValueType::Float);
        assert_eq!(local(3.0, 2.0), Value::Float(1.5));
        let written = 0.1f32;
        assert_eq!(
            local(f64::from(written) * WIDE_SCALE, WIDE_SCALE),
            Value::Float(written)
        );
        assert_eq!(local(f64::NAN, 2.0), Value::Bottom);
        assert_eq!(
            Unit::Local.convert(StoredValue::Bottom, 2.0, ValueType::Float),
            Value::Bottom
        );
    }

    #[test]
    fn a_truncated_length_is_cut_toward_zero() {
        let truncated = |stored: f64| Unit::LocalTruncated.convert(StoredValue::Float(stored), 2.0, ValueType::Int);
        assert_eq!(truncated(7.0), Value::Int(3));
        assert_eq!(truncated(-7.0), Value::Int(-3));
        assert_eq!(truncated(f64::NAN), Value::Bottom);
    }

    #[test]
    fn an_answer_with_no_unit_keeps_its_value_in_the_kind_it_answers_as() {
        let none = |stored: StoredValue, answers_as: ValueType| Unit::None.convert(stored, 2.0, answers_as);
        assert_eq!(none(StoredValue::Int(7), ValueType::Int), Value::Int(7));
        assert_eq!(none(StoredValue::Int(7), ValueType::Float), Value::Float(7.0));
        assert_eq!(none(StoredValue::Float(2.75), ValueType::Float), Value::Float(2.75));
        assert_eq!(none(StoredValue::Float(-2.75), ValueType::Int), Value::Int(-2));
        // Narrowed to 32 bits first, where this is 3.
        assert_eq!(none(StoredValue::Float(2.999_999_999), ValueType::Int), Value::Int(3));
    }

    #[test]
    fn get_hit_var_answers_floats_where_ikemen_go_does() {
        let float_with = |name: &str, unit: Unit| {
            let key = HitVarKey::from_name(name).unwrap();
            assert_eq!(Trigger::HitVariable(key).value_type(), ValueType::Float, "{name}");
            assert_eq!(Trigger::HitVariable(key).unit(), unit, "{name}");
        };
        float_with("xvel", Unit::Local);
        float_with("xveladd", Unit::Local);
        float_with("yveladd", Unit::Local);
        float_with("fall.envshake.freq", Unit::None);
        float_with("fall.envshake.phase", Unit::None);
        float_with("fall.envshake.dir", Unit::None);
        for name in [
            "damage",
            "hittime",
            "guarded",
            "fall.envshake.time",
            "fall.envshake.ampl",
        ] {
            let key = HitVarKey::from_name(name).unwrap();
            assert_eq!(Trigger::HitVariable(key).value_type(), ValueType::Int, "{name}");
        }
    }

    #[test]
    fn a_depth_is_a_float() {
        for trigger in [
            Trigger::Position(Axis::Z),
            Trigger::Velocity(Axis::Z),
            Trigger::HitVelocity(Axis::Z),
        ] {
            assert_eq!(trigger.value_type(), ValueType::Float);
            assert_eq!(trigger.unit(), Unit::Local, "{trigger:?}");
        }
    }

    /// A character whose `localcoord` is 640 wide asks of one 320 wide, in a game 1280 wide:
    /// the depth it stored, 10 of the owner's units, reads as 20 of the asker's.
    #[test]
    fn a_depth_reads_in_the_coordinates_of_whoever_asks() {
        const GAME_UNITS_PER_ASKER_UNIT: f64 = 1280.0 / 640.0;
        const GAME_UNITS_PER_OWNER_UNIT: f64 = 1280.0 / 320.0;
        let stored = StoredValue::Float(10.0 * GAME_UNITS_PER_OWNER_UNIT);
        for trigger in [
            Trigger::Position(Axis::Z),
            Trigger::Velocity(Axis::Z),
            Trigger::HitVelocity(Axis::Z),
        ] {
            assert_eq!(
                trigger
                    .unit()
                    .convert(stored, GAME_UNITS_PER_ASKER_UNIT, trigger.value_type()),
                Value::Float(20.0),
                "{trigger:?}"
            );
        }
    }

    #[test]
    fn standby_reads_its_own_cell() {
        assert_eq!(Trigger::Standby.cell(), Some(crate::cell::STANDBY));
        assert_eq!(Trigger::Standby.value_type(), ValueType::Int);
    }

    /// Every `Const(...)` length a character's file writes as a whole number.
    const WHOLE_NUMBER_LENGTHS: [&str; 15] = [
        "size.ground.back",
        "size.ground.front",
        "size.air.back",
        "size.air.front",
        "size.height",
        "size.attack.dist",
        "size.proj.attack.dist",
        "size.head.pos.x",
        "size.head.pos.y",
        "size.mid.pos.x",
        "size.mid.pos.y",
        "size.shadowoffset",
        "size.draw.offset.x",
        "size.draw.offset.y",
        "movement.airjump.height",
    ];

    /// A whole-number length as `Const(...)` answers it: stored as a fight stores it, in game
    /// units, `owner_scale` of them to each of the owner's units, and read by an asker whose
    /// units are `asker_scale` game units each.
    fn whole_number_length(written: i32, owner_scale: f64, asker_scale: f64) -> Value {
        let trigger = Trigger::Const(ConstKey::from_name("size.ground.back").unwrap());
        trigger.unit().convert(
            StoredValue::Float(f64::from(written) * owner_scale),
            asker_scale,
            trigger.value_type(),
        )
    }

    #[test]
    fn a_whole_number_length_read_by_its_owner_is_what_was_written() {
        for written in [0, 1, 2, 3, 16, 33, 60, 427, 1000, -1, -3, -16, -33, -90, -1000] {
            assert_eq!(
                whole_number_length(written, WIDE_SCALE, WIDE_SCALE),
                Value::Int(written),
                "{written}"
            );
        }
    }

    /// A character whose `localcoord` is 640 wide asks of one 427 wide, in a game 1280 wide.
    #[test]
    fn a_whole_number_length_read_through_another_scale_is_cut_toward_zero() {
        const GAME_UNITS_PER_ASKER_UNIT: f64 = 1280.0 / 640.0;
        // 16 of the owner's units are 47.96… game units, 23.98… of the asker's.
        assert_eq!(
            whole_number_length(16, WIDE_SCALE, GAME_UNITS_PER_ASKER_UNIT),
            Value::Int(23)
        );
        assert_eq!(
            whole_number_length(-16, WIDE_SCALE, GAME_UNITS_PER_ASKER_UNIT),
            Value::Int(-23)
        );
        // 3.5 of the asker's, cut to 3, not rounded to 4.
        assert_eq!(whole_number_length(7, 1.0, 2.0), Value::Int(3));
        assert_eq!(whole_number_length(-7, 1.0, 2.0), Value::Int(-3));
        // Stored as an int, the same.
        let trigger = Trigger::Const(ConstKey::from_name("size.height").unwrap());
        assert_eq!(
            trigger.unit().convert(StoredValue::Int(-7), 2.0, trigger.value_type()),
            Value::Int(-3)
        );
    }

    #[test]
    fn a_whole_number_length_that_is_not_a_number_is_bottom() {
        let trigger = Trigger::Const(ConstKey::from_name("size.ground.front").unwrap());
        let convert = |stored: StoredValue| trigger.unit().convert(stored, WIDE_SCALE, trigger.value_type());
        assert_eq!(convert(StoredValue::Bottom), Value::Bottom);
        assert_eq!(convert(StoredValue::Float(f64::NAN)), Value::Bottom);
    }

    #[test]
    fn every_whole_number_length_answers_as_an_int_cut_toward_zero() {
        for name in WHOLE_NUMBER_LENGTHS {
            let trigger = Trigger::Const(ConstKey::from_name(name).unwrap());
            assert_eq!(trigger.value_type(), ValueType::Int, "{name}");
            assert_eq!(trigger.unit(), Unit::LocalTruncated, "{name}");
        }
    }
}
