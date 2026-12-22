//! [`Node`]: an expression as a tree, which only lives while a character loads.

use crate::{Trigger, Value};

/// An operator on one value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum UnaryOperator {
    Negate,
    LogicalNot,
    BitNot,
}

/// An operator on two values. Each evaluates its left side, then its right, except `&&` and
/// `||`, which follow Ikemen-GO: when the left side settles the result, a false one for `&&` and
/// a true one for `||`, the right side isn't evaluated, so what it would assign or ask `Random`
/// for doesn't happen. They give 1 or 0, as the docs say.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum BinaryOperator {
    Add,
    Subtract,
    Multiply,
    Divide,
    Modulo,
    Power,
    Greater,
    GreaterOrEqual,
    Less,
    LessOrEqual,
    Equal,
    NotEqual,
    BitAnd,
    BitXor,
    BitOr,
    LogicalAnd,
    LogicalXor,
    LogicalOr,
}

impl BinaryOperator {
    #[inline]
    pub fn apply(self, left: Value, right: Value) -> Value {
        match self {
            Self::Add => left + right,
            Self::Subtract => left.subtract(right),
            Self::Multiply => left.multiply(right),
            Self::Divide => left.divide(right),
            Self::Modulo => left.modulo(right),
            Self::Power => left.power(right),
            Self::Greater => left.greater(right),
            Self::GreaterOrEqual => left.greater_or_equal(right),
            Self::Less => left.less(right),
            Self::LessOrEqual => left.less_or_equal(right),
            Self::Equal => left.equal(right),
            Self::NotEqual => left.not_equal(right),
            Self::BitAnd => left.bit_and(right),
            Self::BitXor => left.bit_xor(right),
            Self::BitOr => left.bit_or(right),
            Self::LogicalAnd => left.logical_and(right),
            Self::LogicalXor => left.logical_xor(right),
            Self::LogicalOr => left.logical_or(right),
        }
    }
}

impl UnaryOperator {
    #[inline]
    pub fn apply(self, value: Value) -> Value {
        match self {
            Self::Negate => value.negate(),
            Self::LogicalNot => value.logical_not(),
            Self::BitNot => value.bit_not(),
        }
    }
}

/// The functions on numbers. Each gives bottom on an argument of bottom.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum MathFunction {
    /// # Reference
    ///
    /// - Names: `Abs`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The absolute value of a number: the number without its minus sign. An int gives an int and
    /// a float a float. Bottom, the error value, gives bottom.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | value | An expression: the number. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 200, Close enough to throw]
    /// type = ChangeState
    /// trigger1 = Abs(P2Dist X) < 30
    /// value = 800
    /// ```
    Absolute,
    /// # Reference
    ///
    /// - Names: `ACos`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The arccosine of a number: the angle, in radians, whose cosine it is, from 0 to pi. It
    /// answers a float. A number outside -1 to 1 gives bottom, the error value, and so does
    /// bottom.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | value | An expression: the cosine, from -1 to 1. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Angle from the cosine]
    /// type = VarSet
    /// trigger1 = Time = 0
    /// fv = 0
    /// value = ACos(fvar(1))
    /// ```
    ArcCosine,
    /// # Reference
    ///
    /// - Names: `ASin`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The arcsine of a number: the angle, in radians, whose sine it is, from -pi/2 to pi/2. It
    /// answers a float. A number outside -1 to 1 gives bottom, the error value, and so does
    /// bottom.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | value | An expression: the sine, from -1 to 1. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Angle from the sine]
    /// type = VarSet
    /// trigger1 = Time = 0
    /// fv = 0
    /// value = ASin(fvar(1))
    /// ```
    ArcSine,
    /// # Reference
    ///
    /// - Names: `ATan`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The arctangent of a number: the angle, in radians, whose tangent it is, between -pi/2 and
    /// pi/2. It answers a float. Bottom, the error value, gives bottom.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | value | An expression: the tangent. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1100, Point the fireball where it flies]
    /// type = AngleSet
    /// trigger1 = Vel X != 0
    /// value = -ATan(Vel Y / Vel X) * 180 / Pi
    /// ```
    ArcTangent,
    /// # Reference
    ///
    /// - Names: `Ceil`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The smallest whole number at or above a number, as an int: `Ceil(5.5)` is 6 and
    /// `Ceil(-5.5)` is -5. An int stays as it is. A float past the int range gives the int at
    /// that end. Bottom, the error value, gives bottom.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | value | An expression: the number. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 3000, Power used, rounded up]
    /// type = VarSet
    /// trigger1 = Time = 0
    /// v = 5
    /// value = Ceil(Power / 1000.0)
    /// ```
    Ceiling,
    /// # Reference
    ///
    /// - Names: `Cos`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The cosine of an angle in radians. It answers a float. Bottom, the error value, gives
    /// bottom.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | angle | An expression: the angle, in radians. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Circle across]
    /// type = VelSet
    /// trigger1 = 1
    /// x = 3 * Cos(Time * Pi / 30)
    /// ```
    Cosine,
    /// # Reference
    ///
    /// - Names: `Exp`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The number e raised to the power of a number. It answers a float. Bottom, the error value,
    /// gives bottom.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | value | An expression: the power. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Slow down smoothly]
    /// type = VelSet
    /// trigger1 = 1
    /// x = 8 * Exp(-Time / 20.0)
    /// ```
    Exponential,
    /// # Reference
    ///
    /// - Names: `Floor`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The largest whole number at or below a number, as an int: `Floor(5.5)` is 5 and
    /// `Floor(-5.5)` is -6. An int stays as it is. A float past the int range gives the int at
    /// that end. Bottom, the error value, gives bottom.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | value | An expression: the number. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 3000, Power bars filled]
    /// type = VarSet
    /// trigger1 = Time = 0
    /// v = 5
    /// value = Floor(Power / 1000.0)
    /// ```
    Floor,
    /// # Reference
    ///
    /// - Names: `Ln`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The natural logarithm of a number: the power e must be raised to, to give it. It answers a
    /// float. A number of 0 or below gives bottom, the error value, and so does bottom.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | value | An expression: the number, above 0. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Rise ever slower]
    /// type = PosSet
    /// trigger1 = Time > 0
    /// y = -20 * Ln(Time)
    /// ```
    NaturalLog,
    /// # Reference
    ///
    /// - Names: `Sin`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The sine of an angle in radians. It answers a float. Bottom, the error value, gives bottom.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | angle | An expression: the angle, in radians. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Float up and down]
    /// type = VelSet
    /// trigger1 = 1
    /// y = 2 * Sin(Time * Pi / 30)
    /// ```
    Sine,
    /// # Reference
    ///
    /// - Names: `Tan`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The tangent of an angle in radians. It answers a float. Bottom, the error value, gives
    /// bottom.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | angle | An expression: the angle, in radians. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1100, Fall at an angle of 30 degrees]
    /// type = VelSet
    /// trigger1 = Time = 0
    /// x = 4
    /// y = 4 * Tan(30 * Pi / 180)
    /// ```
    Tangent,
    /// # Reference
    ///
    /// - Names: `Log`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The logarithm of a number in a base: the power the base must be raised to, to give the
    /// number. `Log(2, 64)` is 6. It answers a float. A base or a number of 0 or below gives
    /// bottom, the error value, and so does bottom. A base of 1 gives an infinity, or bottom when
    /// the number is 1 too.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | base | An expression: the base, above 0. |
    /// | value | An expression: the number, above 0. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 3000, Digits of the combo]
    /// type = VarSet
    /// trigger1 = HitCount > 0
    /// v = 6
    /// value = Floor(Log(10, HitCount)) + 1
    /// ```
    Log,
}

/// Which variables `:=` writes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum VariableKind {
    Int,
    Float,
}

/// A prefix that moves a read to another player.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Redirection {
    Parent,
    Root,
    Helper,
    Target,
    Partner,
    Enemy,
    EnemyNear,
    PlayerId,
}

/// One expression, as written.
#[derive(Clone, PartialEq, Debug)]
pub enum Node {
    Int(i32),
    Float(f32),
    Unary {
        operator: UnaryOperator,
        operand: Box<Node>,
    },
    Binary {
        operator: BinaryOperator,
        left: Box<Node>,
        right: Box<Node>,
    },
    /// `value = [low, high]`. Evaluates `value`, `low`, then `high`.
    Interval {
        value: Box<Node>,
        low: Box<Node>,
        high: Box<Node>,
        low_open: bool,
        high_open: bool,
        negated: bool,
    },
    /// `var(index) := value`.
    Assign {
        kind: VariableKind,
        index: Box<Node>,
        value: Box<Node>,
    },
    /// A trigger, with what it was given in parentheses. They are evaluated by whoever
    /// is evaluating the expression, even under a redirection.
    Read {
        trigger: Trigger,
        arguments: Vec<Node>,
    },
    Math {
        function: MathFunction,
        arguments: Vec<Node>,
    },
    /// All three are evaluated, and the result is the type of the one chosen.
    ///
    /// # Reference
    ///
    /// - Names: `IfElse`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Picks one of two values: the second argument when the first is true (not 0), else the
    /// third. It answers the type of the one it picks, and bottom, the error value, when that one
    /// is bottom. All three are evaluated first, so a variable assignment or a `Random` in the
    /// argument not picked still happens: [Cond](../cond/) evaluates only the one it picks.
    ///
    /// After a redirection, as in `Parent, IfElse(...)`, the arguments are still evaluated as the
    /// player that asks; it answers bottom when that player doesn't exist.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | condition | An expression: what is tested. |
    /// | when true | An expression: the answer when the condition is true. |
    /// | when false | An expression: the answer when the condition is false. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 20, Walk forward or back]
    /// type = ChangeAnim
    /// trigger1 = Anim != IfElse(Vel X > 0, 20, 21)
    /// value = IfElse(Vel X > 0, 20, 21)
    /// ```
    ///
    /// ## Differs from M.U.G.E.N 1.1
    ///
    /// The documentation says a condition of bottom gives bottom. Here bottom counts as false, so
    /// `IfElse` answers its third argument.
    IfElse {
        condition: Box<Node>,
        when_true: Box<Node>,
        when_false: Box<Node>,
    },
    /// Only the condition and the chosen branch are evaluated.
    ///
    /// # Reference
    ///
    /// - Names: `Cond`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Picks one of two values, evaluating only the one it picks: the second argument when the
    /// first is true (not 0), else the third. It answers the type of the one it picks. A
    /// condition of bottom, the error value, gives bottom, and neither of the others is evaluated.
    ///
    /// The argument not picked doesn't run, so a variable assignment, a `Random` or a division by
    /// 0 in it doesn't happen, as it would with [IfElse](../ifelse/). After a redirection, as in
    /// `Parent, Cond(...)`, all three arguments are evaluated as that player.
    ///
    /// ## Arguments
    ///
    /// | Argument | What it is |
    /// |---|---|
    /// | condition | An expression: what is tested. |
    /// | when true | An expression: the answer when the condition is true. |
    /// | when false | An expression: the answer when the condition is false. |
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Count the hits only when one lands]
    /// type = VarSet
    /// trigger1 = 1
    /// v = 3
    /// value = Cond(MoveHit = 1, var(3) + 1, var(3))
    /// ```
    Cond {
        condition: Box<Node>,
        when_true: Box<Node>,
        when_false: Box<Node>,
    },
    /// `helper(1), time`. A redirected `Cond` runs all of it as the other player, and any
    /// other trigger only reads from them.
    Redirected {
        redirection: Redirection,
        argument: Option<Box<Node>>,
        read: Box<Node>,
    },
}
