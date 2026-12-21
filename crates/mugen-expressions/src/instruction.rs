//! [`Instruction`]: the bytecode for the expressions that aren't a plain test.
//!
//! One instruction does as much as it can, because each one costs a dispatch and a Cortex-A7
//! mispredicts nearly all of them: a compare with a number holds the number, and
//! a read of a cell holds the cell. Types are worked out when the character loads, so
//! `IntAdd` doesn't look at what it adds.

use crate::{BinaryOperator, MathFunction, Redirection, UnaryOperator, VariableKind};

/// One step of the bytecode. An enum rather than packed words: `match` on it has no range
/// check to pay for, and it reads like what it does.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) enum Instruction {
    PushInt(i32),
    PushFloatBits(u32),
    PushCell(u16),
    PushCellInRange {
        cell: u16,
        low: i32,
        span: u32,
    },
    /// `Command = "x"`: whether the command numbered `index` in the list the program was made
    /// with is true, as [`PushCellInRange`](Self::PushCellInRange) tests its cell, for the player
    /// whose code runs. For another player, which a redirection leads to, it is asked of the
    /// fight ([`TriggerSource::redirected_command`](crate::TriggerSource::redirected_command)).
    PushCommandInRange {
        index: u16,
        low: i32,
        span: u32,
    },
    TopInRange {
        low: i32,
        span: u32,
    },
    /// Replaces the top, for a comparison whose answer is known but whose left side ran.
    SetTopInt(i32),
    AddImmediate(i32),
    MultiplyImmediate(i32),

    IntAdd,
    IntSubtract,
    IntMultiply,
    IntDivide,
    IntModulo,
    BitAnd,
    BitOr,
    BitXor,
    FloatAdd,
    FloatSubtract,
    FloatMultiply,
    IntGreater,
    IntGreaterOrEqual,
    IntLess,
    IntLessOrEqual,
    IntEqual,
    IntNotEqual,
    FloatGreater,
    FloatGreaterOrEqual,
    FloatLess,
    FloatLessOrEqual,
    FloatEqual,
    FloatNotEqual,
    IntToFloat,

    /// `!`, which leaves bottom as it is.
    Not,
    /// 1 for a true value, 0 for any other.
    Truthy,
    LogicalXor,
    /// After the left side of `&&`: a false one ends it at the place given, as 0, and the right
    /// side isn't evaluated. A true one is dropped, and the right side comes next.
    FalseSkip(u32),
    /// After the left side of `||`: a true one ends it at the place given, as 1, and the right
    /// side isn't evaluated. A false one is dropped, and the right side comes next.
    TrueSkip(u32),

    /// Either side's type is only known when it runs.
    AnyBinary(BinaryOperator),
    AnyUnary(UnaryOperator),
    Interval {
        low_open: bool,
        high_open: bool,
        negated: bool,
    },
    Math {
        function: MathFunction,
        argument_count: u8,
    },

    Read {
        read: u16,
        takes_argument: bool,
    },
    RedirectedRead {
        read: u16,
        takes_argument: bool,
        redirection: Redirection,
        has_argument: bool,
    },

    IfElse,
    ConditionalJump {
        otherwise: u32,
        end: u32,
    },
    Jump(u32),
    Assign(VariableKind),

    /// A redirected `Cond`: all of it runs as the other player. Jumps to `end` if there isn't one.
    EnterRedirection {
        redirection: Redirection,
        has_argument: bool,
        end: u32,
    },
    LeaveRedirection,
    /// Any other redirected function, whose arguments are the caller's. Leaves whether the
    /// other player exists, for [`BottomUnless`](Self::BottomUnless) afterwards.
    RedirectionExists {
        redirection: Redirection,
        has_argument: bool,
    },
    BottomUnless,

    Return,
}

const _: () = assert!(core::mem::size_of::<Instruction>() <= 12);
