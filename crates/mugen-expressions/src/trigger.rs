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
    AiLevel,
    Alive,
    Animation,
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
    AnimationExists,
    AnimationTime,
    BackEdge,
    BackEdgeBodyDistance,
    BackEdgeDistance,
    BottomEdge,
    CameraPosition(ScreenAxis),
    CameraZoom,
    CanRecover,
    /// `AILevel` where it is asked to tell what kind of fight this is, and so answers with the
    /// level the computer plays the player at, 0 for a person's. [`Self::AiLevel`]
    /// is the same word anywhere else, where it would start a character's own computer player
    /// and answers 0. Which one a text reads as is [`Names::tell_who_plays`]'s to say.
    ///
    /// [`Names::tell_who_plays`]: crate::Names::tell_who_plays
    ComputerLevel,
    Const(ConstKey),
    Const240p,
    Const480p,
    Const720p,
    Control,
    DrawGame,
    Facing,
    FrontEdge,
    FrontEdgeBodyDistance,
    FrontEdgeDistance,
    FloatVariable,
    GameHeight,
    GameTime,
    GameWidth,
    HitCount,
    HitFall,
    HitOver,
    HitPauseTime,
    HitShakeOver,
    HitVariable(HitVarKey),
    HitVelocity(Axis),
    /// # Reference
    ///
    /// - Names: `ID`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The player's ID number, which no other player or helper has in the match. It answers an
    /// int.
    ///
    /// Root players get theirs first, after one number for each helper the game has room for
    /// (`HelperMax` in `mugen.cfg`, from 4 to 56): with room for 56 helpers, the first root
    /// player's ID is 56 and the second's 57. Each helper made after, and each team member that
    /// comes in, takes the next number no one has had yet. Use it with the `PlayerID`
    /// redirection and [PlayerIDExist](../playeridexist/). It isn't the `id` a `Helper`
    /// controller gives, which [IsHelper](../ishelper/) and [NumHelper](../numhelper/) read.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Remember the nearest enemy]
    /// type = VarSet
    /// trigger1 = Time = 0
    /// v = 10
    /// value = EnemyNear, ID
    /// ```
    Id,
    /// # Reference
    ///
    /// - Names: `InGuardDist`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// 1 while an enemy's attack is close enough for the player to guard it, else 0. It answers
    /// an int.
    ///
    /// An enemy, a helper too, counts while its move type is `A` (attacking) and the player is in
    /// front of it, nearer than its guard distance: the `guard.dist` of its `HitDef`, or else the
    /// `attack.dist` of its constants. An attack that only hits its own side (`affectteam = F`)
    /// doesn't count. An enemy's projectile with an attack counts the same way, by its own guard
    /// distance.
    ///
    /// It is worked out once a tick, for everyone at once, when hits are checked, so the player's
    /// states read what the last check found. This follows Ikemen-GO.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -1, Taunt out of reach]
    /// type = ChangeState
    /// trigger1 = !InGuardDist && Ctrl && StateType = S
    /// trigger1 = Command = "taunt"
    /// value = 195
    /// ```
    InGuardDistance,
    /// `IsHelper` with no ID: whether the player is any helper.
    ///
    /// # Reference
    ///
    /// - Names: `IsHelper`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// 1 if the player is a helper, else 0. It answers an int.
    ///
    /// With an ID, `IsHelper(1234)`, it is 1 only for a helper the `Helper` controller made with
    /// that `id`. A helper made without one has the ID 0, so `IsHelper(0)` finds it. Without an
    /// ID, any helper counts.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | id | Optional, an expression: the helper ID to look for. A float is cut toward zero. If it is bottom, the answer is bottom. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -2, Only the player plays the sound]
    /// type = PlaySnd
    /// trigger1 = !IsHelper && Time = 0
    /// value = 5, 0
    /// ```
    IsHelper,
    /// `IsHelper(id)`: whether the player is a helper with that ID, 0 among them.
    IsHelperWithId,
    /// # Reference
    ///
    /// - Names: `IsHomeTeam`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// 1 if the player's side is the home team, else 0. It answers an int.
    ///
    /// In arcade, team arcade, team co-op, survival and survival co-op, the side the computer
    /// plays is the home team. In every other mode, versus and training among them, the left
    /// side is. A helper answers as its parent does.
    IsHomeTeam,
    /// # Reference
    ///
    /// - Names: `LeftEdge`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Where the left edge of the screen is on the stage, counted from the stage's middle. It
    /// answers a float, in the units of the character whose states ask (its `localcoord`).
    ///
    /// It is `CameraPos X - GameWidth / 2`, so a camera zoomed out puts it further left.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 0, Near the left edge]
    /// type = VarSet
    /// trigger1 = Pos X + CameraPos X - LeftEdge < 20
    /// v = 5
    /// value = 1
    /// ```
    LeftEdge,
    /// # Reference
    ///
    /// - Names: `Life`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The player's life, from 0 to its [LifeMax](../lifemax/). It answers an int.
    ///
    /// A helper has life of its own, apart from its root's.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -1, Last stand]
    /// type = ChangeState
    /// trigger1 = Life < LifeMax / 4 && Ctrl && StateType = S
    /// trigger1 = Command = "x"
    /// value = 3000
    /// ```
    Life,
    /// # Reference
    ///
    /// - Names: `LifeMax`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The most life the player can have. It answers an int.
    ///
    /// A root player's is `life` in the `[Data]` section of its constants, times the game's Life
    /// option, times what the team rules give its side: more when one player fights a Simul team,
    /// for example. A helper's is its parent's as it is made, and the helper starts with that much
    /// life, as in Ikemen-GO.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 0, Low on life]
    /// type = VarSet
    /// trigger1 = Life * 4 < LifeMax
    /// v = 3
    /// value = 1
    /// ```
    LifeMaximum,
    /// # Reference
    ///
    /// - Names: `Lose`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// 1 once the player's side has lost the round, else 0. It answers an int.
    ///
    /// It turns 1 on the tick the round is decided, by a knockout or by time running out, and
    /// stays 1 until the next round. Nobody loses a draw. A helper answers as its root does.
    /// [LoseKO](../loseko/) and [LoseTime](../losetime/) tell how the round was lost.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 5150, Sound when beaten]
    /// type = PlaySnd
    /// trigger1 = Lose && Time = 0
    /// value = 11, 0
    /// ```
    Lose,
    /// # Reference
    ///
    /// - Names: `LoseKO`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// 1 once the player's side has lost the round by a knockout, else 0. It answers an int.
    ///
    /// It turns 1 on the tick the knockout decides the round and stays 1 until the next round.
    /// A helper answers as its root does. See [Lose](../lose/) and [LoseTime](../losetime/).
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 5150, Knocked out]
    /// type = VarSet
    /// trigger1 = LoseKO
    /// v = 0
    /// value = 1
    /// ```
    LoseKo,
    /// # Reference
    ///
    /// - Names: `LoseTime`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// 1 once the player's side has lost the round when time ran out, else 0. It answers an int.
    ///
    /// It turns 1 on the tick the time runs out with the other side ahead, and stays 1 until the
    /// next round. A helper answers as its root does. See [Lose](../lose/) and
    /// [LoseKO](../loseko/).
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 170, Lost on time]
    /// type = ChangeAnim
    /// trigger1 = LoseTime && Time = 0
    /// value = 171
    /// ```
    LoseTime,
    /// # Reference
    ///
    /// - Names: `MatchNo`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The number of the match being played, from 1. It answers an int.
    ///
    /// In the arcade modes it goes up by one with each match of the run. A continue plays the same
    /// match again, with the same number. In every other mode, versus and survival among them,
    /// it is 1.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 191, Longer intro in the first match]
    /// type = ChangeState
    /// trigger1 = MatchNo = 1 && RoundNo = 1
    /// value = 192
    /// ```
    MatchNumber,
    /// # Reference
    ///
    /// - Names: `MatchOver`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// 1 once the match is decided, else 0. It answers an int.
    ///
    /// It turns 1 when the round that decides the match is counted: `over.hittime` ticks after
    /// the round ends, from the `[Round]` section of the fight screen's `fight.def`. A match that
    /// ends in a draw is decided too. A helper answers as its root does.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 180, Last win pose]
    /// type = ChangeState
    /// trigger1 = MatchOver && Win
    /// value = 181
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// The documentation says it stays 0 until the win poses start. Here, as in Ikemen-GO, it is 1
    /// from `over.hittime` on, which usually comes before them.
    MatchOver,
    /// # Reference
    ///
    /// - Names: `MoveContact`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Whether the player's attack has touched an enemy, hit or guarded: 0 if not, else how long
    /// ago. It answers an int.
    ///
    /// When the attack touches, it becomes 1. It stays 1 through the player's hit pause, then
    /// goes up by one on each tick. It goes back to 0 when the player enters a state without
    /// `movehitpersist = 1`, or runs `MoveHitReset`. [MoveHit](../movehit/),
    /// [MoveGuarded](../moveguarded/) and [MoveReversed](../movereversed/) count the same way:
    /// a guard sets `MoveGuarded` and `MoveContact` and takes `MoveHit` back to 0; a hit does the
    /// opposite.
    ///
    /// Only the player's own attacks count, not its projectiles' (see
    /// [ProjContact](../projcontact/)). It isn't checked that the player is attacking: in any
    /// other state it answers what is left there.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 200, Cancel into the next punch]
    /// type = ChangeState
    /// trigger1 = MoveContact && Command = "x"
    /// value = 210
    /// ```
    MoveContact,
    /// # Reference
    ///
    /// - Names: `MoveGuarded`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Whether an enemy guarded the player's attack: 0 if not, else how long ago. It answers an
    /// int.
    ///
    /// When a guard lands, it becomes 1, [MoveContact](../movecontact/) too, and
    /// [MoveHit](../movehit/) goes back to 0. It stays 1 through the player's hit pause, then goes
    /// up by one on each tick, until the player enters a state without `movehitpersist = 1` or
    /// runs `MoveHitReset`. A later hit of the same move takes it back to 0. Only the player's own
    /// attacks count, not its projectiles' (see [ProjGuarded](../projguarded/)).
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 200, Push back on guard]
    /// type = VelSet
    /// trigger1 = MoveGuarded = 1
    /// x = -4
    /// ```
    MoveGuarded,
    /// # Reference
    ///
    /// - Names: `MoveHit`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Whether the player's attack hit an enemy: 0 if not, else how long ago. It answers an int.
    ///
    /// When a hit lands, it becomes 1, [MoveContact](../movecontact/) too, and
    /// [MoveGuarded](../moveguarded/) goes back to 0. A `ReversalDef` that reverses an attack
    /// sets it too. It stays 1 through the player's hit pause, then goes up by one on each tick,
    /// until the player enters a state without `movehitpersist = 1` or runs `MoveHitReset`. A
    /// later guard of the same move takes it back to 0. Only the player's own attacks count, not
    /// its projectiles' (see [ProjHit](../projhit/)).
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 210, Combo into a special]
    /// type = ChangeState
    /// trigger1 = MoveHit && Command = "QCF_x"
    /// value = 1000
    /// ```
    MoveHit,
    /// # Reference
    ///
    /// - Names: `MoveReversed`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Whether an enemy's `ReversalDef` reversed the player's attack: 0 if not, else how long ago.
    /// It answers an int.
    ///
    /// When the attack is reversed, it becomes 1. It stays 1 through the player's hit pause,
    /// then goes up by one on each tick, until the player enters a state without
    /// `movehitpersist = 1` or runs `MoveHitReset`, as [MoveContact](../movecontact/) does.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 200, Reversed]
    /// type = VarSet
    /// trigger1 = MoveReversed = 1
    /// v = 7
    /// value = 1
    /// ```
    MoveReversed,
    /// # Reference
    ///
    /// - Names: `MoveType`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Whether the player's move type is the one written: `MoveType = A`. It answers an int, 1 or
    /// 0.
    ///
    /// The move type is `A` while attacking, `I` while idle and `H` while being hit. Each state
    /// sets it with `movetype` in its `[Statedef]`. Only the first letter of the word counts, any
    /// case, so `MoveType = attack` is `MoveType = A`, as in Ikemen-GO. A letter other than `A`,
    /// `I` or `H` doesn't load. [P2MoveType](../p2movetype/) asks of the opponent.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | operator | `=` or `!=`, no other. |
    /// | move type | `A`, `I` or `H`. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -1, Counter only when not being hit]
    /// type = ChangeState
    /// trigger1 = MoveType != H && Ctrl
    /// trigger1 = Command = "y"
    /// value = 220
    /// ```
    MoveType {
        value: MoveType,
        negated: bool,
    },
    /// # Reference
    ///
    /// - Names: `Name`, `P1Name`, `P2Name`, `P3Name`, `P4Name`, `AuthorName`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Whether a player's name is the one written: `Name = "Kung Fu Man"`. It answers an int, 1 or
    /// 0.
    ///
    /// The name is `name` in the `[Info]` section of the character's `.def` file, not the
    /// `displayname` shown on screen. Case doesn't count: `"kung fu man"` is the same name. A
    /// helper's name is its root's.
    ///
    /// - `Name` and `P1Name` read the player's own.
    /// - `P2Name` reads its opponent's, `P2`: the nearest enemy root player, or helper of the
    ///   `player` type, that isn't lying knocked out.
    /// - `P3Name` reads its teammate's: P3's for P1 and P1's for P3, P4's for P2 and P2's for P4.
    /// - `P4Name` reads its second opponent's: the nearest enemy of the same kind other than `P2`.
    /// - `AuthorName` reads the `author` of the player's own character instead.
    ///
    /// When there is no one to read, as with no teammate, `=` is false and `!=` true, whatever
    /// the name.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | operator | `=` or `!=`, no other, with nothing before it. |
    /// | name | The name, in double quotes. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 191, Intro against an old rival]
    /// type = ChangeState
    /// trigger1 = P2Name = "Kung Fu Man"
    /// value = 192
    /// ```
    Name {
        owner: NameOwner,
        text: u16,
        negated: bool,
    },
    /// # Reference
    ///
    /// - Names: `NumEnemy`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How many players fight on the other side. It answers an int.
    ///
    /// It counts the other side's root players, knocked out or not, as the match starts: 2
    /// against a Simul team of two, 1 against a single player or a team that fights in turns.
    /// Helpers don't count. A helper answers as its parent does.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -2, Against a team]
    /// type = VarSet
    /// trigger1 = NumEnemy > 1
    /// v = 15
    /// value = 1
    /// ```
    EnemyCount,
    /// # Reference
    ///
    /// - Names: `NumExplod`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How many explods the player has. It answers an int.
    ///
    /// With an ID, `NumExplod(1234)`, it counts only those whose `id` is 1234. Without an ID, or
    /// with -1 or less, it counts all of them. The animations `GameMakeAnim` shows for the player
    /// count too, as in Ikemen-GO.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | id | Optional, an expression: the explod ID to count. -1 or less counts every one. If it is bottom, the answer is bottom. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Aura once]
    /// type = Explod
    /// trigger1 = NumExplod(1000) = 0
    /// anim = 1000
    /// id = 1000
    /// ```
    ExplodCount,
    /// # Reference
    ///
    /// - Names: `NumHelper`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How many helpers the player has. It answers an int.
    ///
    /// It counts every helper of the player's root, those its helpers made included, so a helper
    /// counts itself and its brothers. With an ID, `NumHelper(1234)`, it counts only helpers made
    /// with that `id`. Without an ID, or with 0 or less, it counts all of them.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | id | Optional, an expression: the helper ID to count. 0 or less counts every one. If it is bottom, the answer is bottom. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1100, One fireball helper at a time]
    /// type = Helper
    /// trigger1 = NumHelper(1100) = 0
    /// id = 1100
    /// stateno = 1110
    /// ```
    HelperCount,
    /// # Reference
    ///
    /// - Names: `NumPartner`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How many partners fight beside the player. It answers an int.
    ///
    /// It counts the other root players of the player's side as the match starts: 1 in a Simul
    /// team of two, 0 for a single player or a team that fights in turns. Helpers don't count. A
    /// helper answers as its parent does.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -2, Has a partner]
    /// type = VarSet
    /// trigger1 = NumPartner > 0 && Partner, Life < 200
    /// v = 16
    /// value = 1
    /// ```
    PartnerCount,
    /// # Reference
    ///
    /// - Names: `NumProj`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How many of the player's projectiles are flying. It answers an int.
    ///
    /// A projectile that is playing its hit, cancel or remove action no longer counts. The count
    /// is taken once a tick, when hits are checked, so a projectile fired on this tick counts
    /// from the next. A helper's projectiles are its root's: they count for the root, and a
    /// helper answers 0.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -1, Fireball]
    /// type = ChangeState
    /// trigger1 = NumProj = 0 && Ctrl
    /// trigger1 = Command = "QCF_x"
    /// value = 1000
    /// ```
    ProjectileCount,
    /// # Reference
    ///
    /// - Names: `NumProjID`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How many of the player's projectiles with a given `projid` are flying. It answers an int.
    ///
    /// A projectile that is playing its hit, cancel or remove action no longer counts. A
    /// negative ID counts those with the ID 0. A helper's projectiles are its root's: they count
    /// for the root, and a helper answers 0.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | id | An expression: the `projid` to count. A negative one is 0. If it is bottom, the answer is bottom. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -1, Second fireball]
    /// type = ChangeState
    /// trigger1 = NumProjID(1000) < 2 && Ctrl
    /// trigger1 = Command = "QCF_x"
    /// value = 1000
    /// ```
    ProjectileCountById,
    /// # Reference
    ///
    /// - Names: `NumTarget`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How many targets the player has: the players its attacks reached that it still holds as
    /// targets. It answers an int.
    ///
    /// With an ID, `NumTarget(1234)`, it counts only targets whose last hit had that `id` in its
    /// `HitDef`. Without an ID, or with -1 or less, it counts all of them. A target that has left
    /// the fight doesn't count.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | id | Optional, an expression: the hit ID to count. -1 or less counts every one. If it is bottom, the answer is bottom. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 820, Throw held]
    /// type = TargetBind
    /// trigger1 = NumTarget(820) > 0
    /// id = 820
    /// pos = 30, 0
    /// ```
    TargetCount,
    /// # Reference
    ///
    /// - Names: `P2BodyDist`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How far the player's opponent's body is from the player's, one part at a time. It answers
    /// a float, in the units of the character whose states ask (its `localcoord`).
    ///
    /// The opponent is `P2`: the nearest enemy root player, or helper of the `player` type, that
    /// isn't lying knocked out. `P2BodyDist X` goes from the front of the player's body to the
    /// near edge of P2's, along where the player faces: 0 when they stand side by side, negative
    /// when they overlap. The width of each body is its `ground.front` and `ground.back`, or in
    /// the air `air.front` and `air.back`, from `[Size]`, with what `Width` adds. `P2BodyDist Y`
    /// is the same as [P2Dist](../p2dist/) Y: P2's height less the player's, negative when P2 is
    /// higher. `P2BodyDist Z` is 0: the fight has no depth.
    ///
    /// For a character made for versions older than 1.0, `X` is cut toward zero to a whole
    /// number, as in Ikemen-GO. With no `P2`, it answers bottom, the error value.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | part | `X`, `Y` or `Z`, after the name and a space: `P2BodyDist X`. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -1, Close punch]
    /// type = ChangeState
    /// trigger1 = P2BodyDist X < 20 && Ctrl
    /// trigger1 = Command = "x"
    /// value = 205
    /// ```
    OpponentBodyDistance(Axis),
    /// # Reference
    ///
    /// - Names: `P2Dist`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How far the player's opponent is from the player, one part at a time. It answers a float,
    /// in the units of the character whose states ask (its `localcoord`).
    ///
    /// The opponent is `P2`: the nearest enemy root player, or helper of the `player` type, that
    /// isn't lying knocked out. `P2Dist X` is how far P2's axis is in front of the player's,
    /// along where the player faces: negative when P2 is behind. `P2Dist Y` is P2's height less
    /// the player's: negative when P2 is higher. `P2Dist Z` is 0: the fight has no depth.
    /// [P2BodyDist](../p2bodydist/) measures from the edges of their bodies.
    ///
    /// For a character made for versions older than 1.0, `X` is cut toward zero to a whole
    /// number, as in Ikemen-GO. With no `P2`, it answers bottom, the error value.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | part | `X`, `Y` or `Z`, after the name and a space: `P2Dist X`. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -1, Anti-air]
    /// type = ChangeState
    /// trigger1 = P2Dist Y < -40 && P2Dist X < 60 && Ctrl
    /// trigger1 = Command = "y"
    /// value = 230
    /// ```
    OpponentDistance(Axis),
    /// # Reference
    ///
    /// - Names: `P2Life`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The life of the player's opponent, `P2`. It answers an int.
    ///
    /// `P2` is the nearest enemy root player, or helper of the `player` type, that isn't lying
    /// knocked out. It is read as it is when asked, so a change earlier in the tick shows. With
    /// no `P2`, it answers bottom, the error value. See [Life](../life/).
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -1, Finisher]
    /// type = ChangeState
    /// trigger1 = P2Life < 100 && Ctrl && Power >= 1000
    /// trigger1 = Command = "QCF_x"
    /// value = 3000
    /// ```
    OpponentLife,
    /// # Reference
    ///
    /// - Names: `P2MoveType`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Whether the move type of the player's opponent, `P2`, is the one written:
    /// `P2MoveType = A`. It answers an int, 1 or 0.
    ///
    /// `P2` is the nearest enemy root player, or helper of the `player` type, that isn't lying
    /// knocked out. It is read as it is when asked, so a change earlier in the tick shows. The
    /// letters and how they are read are those of [MoveType](../movetype/). With no `P2`, it
    /// answers bottom, the error value.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | operator | `=` or `!=`, no other. |
    /// | move type | `A`, `I` or `H`. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -1, Punish a whiff]
    /// type = ChangeState
    /// trigger1 = P2MoveType = A && P2BodyDist X < 30 && Ctrl
    /// trigger1 = Command = "y"
    /// value = 240
    /// ```
    OpponentMoveType {
        value: MoveType,
        negated: bool,
    },
    /// # Reference
    ///
    /// - Names: `P2StateNo`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The number of the state the player's opponent, `P2`, is in. It answers an int.
    ///
    /// `P2` is the nearest enemy root player, or helper of the `player` type, that isn't lying
    /// knocked out. It is read as it is when asked, so a change earlier in the tick shows. With
    /// no `P2`, as once the round is won, it answers bottom, the error value.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -1, Chase a fallen opponent]
    /// type = ChangeState
    /// trigger1 = P2StateNo = 5100 && Ctrl
    /// value = 250
    /// ```
    OpponentStateNumber,
    /// # Reference
    ///
    /// - Names: `P2StateType`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Whether the state type of the player's opponent, `P2`, is the one written:
    /// `P2StateType = A`. It answers an int, 1 or 0.
    ///
    /// The state type is `S` standing, `C` crouching, `A` in the air and `L` lying down. Only the
    /// first letter of the word counts, any case, as in Ikemen-GO; another letter doesn't load.
    /// `P2` is the nearest enemy root player, or helper of the `player` type, that isn't lying
    /// knocked out. It is read as it is when asked, so a change earlier in the tick shows. With
    /// no `P2`, it answers bottom, the error value. [StateType](../statetype/) asks of the
    /// player.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | operator | `=` or `!=`, no other. |
    /// | state type | `S`, `C`, `A` or `L`. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -1, Anti-air kick]
    /// type = ChangeState
    /// trigger1 = P2StateType = A && Ctrl
    /// trigger1 = Command = "b"
    /// value = 235
    /// ```
    OpponentStateType {
        value: StateType,
        negated: bool,
    },
    /// # Reference
    ///
    /// - Names: `PalNo`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The number of the palette chosen for the player at character select, from 1. It answers
    /// an int.
    ///
    /// A helper has its parent's.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 0, Shadow colors]
    /// type = PalFX
    /// trigger1 = PalNo = 12
    /// time = 1
    /// add = -40, -40, -40
    /// ```
    PaletteNumber,
    /// # Reference
    ///
    /// - Names: `ParentDist`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How far a helper's parent is from it, one part at a time. It answers a float, in the units
    /// of the character whose states ask (its `localcoord`).
    ///
    /// `ParentDist X` is how far the parent's axis is in front of the helper's, along where the
    /// helper faces: negative when the parent is behind. `ParentDist Y` is the parent's height
    /// less the helper's: negative when the parent is higher. `ParentDist Z` is 0: the fight has
    /// no depth. For a character made for versions older than 1.0, `X` is cut toward zero to a
    /// whole number, as in Ikemen-GO.
    ///
    /// With no parent, it answers bottom, the error value: a root player has none, and a helper
    /// whose parent has left the fight has none any more.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | part | `X`, `Y` or `Z`, after the name and a space: `ParentDist X`. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1110, Back to the parent]
    /// type = VelSet
    /// trigger1 = ParentDist X > 0
    /// x = 3
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// The documentation counts a parent that is knocked out as gone. Here, as in Ikemen-GO, a
    /// parent is there until it leaves the fight, knocked out or not.
    ParentDistance(Axis),
    /// # Reference
    ///
    /// - Names: `PlayerIDExist`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// 1 if a player or helper with the given [ID](../id/) is in the fight, else 0. It answers an
    /// int.
    ///
    /// It isn't a target's hit ID: see [NumTarget](../numtarget/) for those.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | id | An expression: the ID to look for. A float is cut toward zero. If it is bottom, the answer is bottom. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Follow the one remembered]
    /// type = PosSet
    /// trigger1 = PlayerIDExist(var(10))
    /// x = PlayerID(var(10)), Pos X
    /// ```
    PlayerIdExists,
    /// # Reference
    ///
    /// - Names: `Pos`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Where the player is, one part at a time. It answers a float, in the units of the character
    /// whose states ask (its `localcoord`).
    ///
    /// `Pos X` counts from the middle of the screen, where the camera looks, not from the middle
    /// of the stage: add [CameraPos](../camerapos/) X for that. Negative is to the left. `Pos Y`
    /// counts from the floor: negative is above it.
    ///
    /// `Pos Z` is a depth into the screen, which only Ikemen-GO reads. The fight has no depth, so
    /// it answers where the stage starts the player in depth: `p1startz` and the like in the
    /// stage's `[PlayerInfo]`, its root's for a helper. This follows Ikemen-GO.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | part | `X`, `Y` or `Z`, after the name and a space: `Pos Y`. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 50, Land]
    /// type = ChangeState
    /// trigger1 = Vel Y > 0 && Pos Y >= 0
    /// value = 52
    /// ```
    Position(Axis),
    /// # Reference
    ///
    /// - Names: `Power`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The power of the player's side. It answers an int.
    ///
    /// Power belongs to the side: what any of its players or helpers gains or spends goes to its
    /// leader, and every one of them reads the same amount, from 0 to
    /// [PowerMax](../powermax/). From the tick the round is decided, it no longer changes.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State -1, Super]
    /// type = ChangeState
    /// trigger1 = Power >= 1000 && Ctrl
    /// trigger1 = Command = "super"
    /// value = 3000
    /// ```
    Power,
    /// # Reference
    ///
    /// - Names: `PowerMax`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The most power the player's side can hold. It answers an int.
    ///
    /// It is `power` in the `[Data]` section of the constants of the side's leader, its first
    /// player, 3000 when it isn't written. A Simul partner reads its leader's too, and a helper
    /// its parent's. See [Power](../power/).
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 0, Full bar glow]
    /// type = PalFX
    /// trigger1 = Power = PowerMax
    /// time = 1
    /// add = 30, 30, 30
    /// ```
    PowerMaximum,
    /// # Reference
    ///
    /// - Names: `PrevStateNo`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The number of the state the player was in before the one it is in. It answers an int.
    ///
    /// It is set each time the player changes state, to the state it leaves. A change to the
    /// state it is in already sets it to that same number.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 52, Land from a super jump]
    /// type = ChangeAnim
    /// trigger1 = Time = 0 && PrevStateNo = 1500
    /// value = 1510
    /// ```
    PreviousStateNumber,
    /// # Reference
    ///
    /// - Names: `ProjCancelTime`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How many ticks ago one of the player's projectiles was cancelled, or -1. It answers an int.
    ///
    /// Only the last contact any of the player's projectiles made counts. If it was a cancel, by
    /// the chosen projectile, this is how long ago; else -1, as it is before any contact. A
    /// projectile is cancelled when an enemy's projectile takes its last hit, or an enemy's
    /// attack that hits projectiles strikes it. The time is 0 on the first tick the player's
    /// states run after it, then goes up by one on each of the player's ticks out of hit pause.
    /// A helper's projectiles are its root's, so a helper answers -1.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | id | An expression: the `projid` of the projectile, 0 for any. A negative one is 0. If it is bottom, the answer is bottom. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Cancelled fireball]
    /// type = ChangeState
    /// trigger1 = ProjCancelTime(1000) = 0
    /// value = 1050
    /// ```
    ProjectileCancelTime,
    /// # Reference
    ///
    /// - Names: `ProjHit`, `ProjGuarded`, `ProjContact`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Whether the last contact of the player's projectiles was a hit, a guard, or either, and
    /// when. It answers an int, 1 or 0.
    ///
    /// `ProjHit` looks for a hit, `ProjGuarded` for a guard and `ProjContact` for either. Only the
    /// last contact any of the player's projectiles made counts, and each hit of a projectile that
    /// hits several times is a new contact. An ID written right after the name, `ProjHit1234`,
    /// looks only at the projectile with that `projid`; with no ID, or 0, at any.
    ///
    /// `ProjHit = 1` is true from the contact until the player's next tick out of hit pause: one
    /// tick, unless a pause holds the player. `ProjHit = 0` is true on every other. With a time,
    /// `ProjHit = 1, < 15` is true while the contact is less than 15 ticks old, and
    /// `ProjHit = 0, < 15` while it isn't. The time is 0 on the first tick the player's states
    /// run after the contact, then goes up by one on each of the player's ticks out of hit
    /// pause. A helper's projectiles are its root's, so a helper never finds a contact.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | id | Optional digits right after the name: the `projid` to look for. None, or 0, looks at any projectile. |
    /// | value | After `=`: 1 asks whether it happened, 0 whether it didn't. |
    /// | time | Optional, after a comma: `=`, `!=`, `<`, `>`, `<=` or `>=` and a number, or `=` or `!=` and an interval such as `[0, 10]`, compared with how many ticks ago it happened. Without it, `= 0`. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Follow up a fireball that hit]
    /// type = ChangeState
    /// trigger1 = ProjHit1000 = 1, < 20
    /// trigger1 = Command = "x"
    /// value = 1020
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// The documentation gives only `=` before the value. Here whatever stands before the `=` is
    /// passed over, so `ProjHit != 1` reads as `ProjHit = 1`, and any value but 0 counts as 1.
    ProjectileContact {
        contact: ProjectileContact,
        id: i32,
        expected: bool,
        time: IntegerRange,
    },
    /// # Reference
    ///
    /// - Names: `ProjHitTime`, `ProjGuardedTime`, `ProjContactTime`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How many ticks ago the player's projectiles last hit, were guarded, or either, or -1. It
    /// answers an int.
    ///
    /// Only the last contact any of the player's projectiles made counts. `ProjHitTime` answers
    /// how long ago it was if it was a hit, `ProjGuardedTime` if it was a guard, and
    /// `ProjContactTime` if it was either, by the chosen projectile. Otherwise, as before any
    /// contact, they answer -1. The time is 0 on the first tick the player's states run after the
    /// contact, then goes up by one on each of the player's ticks out of hit pause. A helper's
    /// projectiles are its root's, so a helper answers -1.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | id | An expression: the `projid` of the projectile, 0 for any. A negative one is 0. If it is bottom, the answer is bottom. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Follow up a fireball that touched]
    /// type = ChangeState
    /// trigger1 = ProjContactTime(1000) = [0, 19]
    /// trigger1 = Command = "x"
    /// value = 1020
    /// ```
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
