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
    Absolute,
    ArcCosine,
    ArcSine,
    ArcTangent,
    Ceiling,
    Cosine,
    Exponential,
    Floor,
    NaturalLog,
    Sine,
    Tangent,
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
    IfElse {
        condition: Box<Node>,
        when_true: Box<Node>,
        when_false: Box<Node>,
    },
    /// Only the condition and the chosen branch are evaluated.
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
