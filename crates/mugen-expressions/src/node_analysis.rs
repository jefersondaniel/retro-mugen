//! What can be known about a [`Node`] before it runs.

use crate::cell::{self, CellTest};
use crate::{BinaryOperator, IntegerRange, MathFunction, Node, Trigger, UnaryOperator, ValueType, VariableKind};

/// What a node's value will be, when that can be known. A value of bottom has bits of 0,
/// so it needs no type of its own where bottom counts as 0, which is nearly everywhere.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StaticType {
    Int,
    Float,
    /// Depends on which branch of an `IfElse` or `Cond` runs.
    Either,
}

impl From<ValueType> for StaticType {
    fn from(value: ValueType) -> Self {
        match value {
            ValueType::Int => Self::Int,
            ValueType::Float => Self::Float,
        }
    }
}

impl Node {
    pub(crate) fn static_type(&self) -> StaticType {
        use BinaryOperator as Binary;
        match self {
            Node::Int(_) => StaticType::Int,
            Node::Float(_) => StaticType::Float,
            Node::Unary { operator, operand } => match operator {
                UnaryOperator::LogicalNot => StaticType::Int,
                UnaryOperator::Negate => operand.static_type(),
                UnaryOperator::BitNot => match operand.static_type() {
                    StaticType::Int => StaticType::Int,
                    _ => StaticType::Either,
                },
            },
            Node::Binary { operator, left, right } => match operator {
                Binary::Greater
                | Binary::GreaterOrEqual
                | Binary::Less
                | Binary::LessOrEqual
                | Binary::Equal
                | Binary::NotEqual
                | Binary::LogicalAnd
                | Binary::LogicalOr
                | Binary::LogicalXor => StaticType::Int,
                Binary::Power => StaticType::Either,
                Binary::Modulo | Binary::BitAnd | Binary::BitOr | Binary::BitXor => {
                    if left.static_type() == StaticType::Int && right.static_type() == StaticType::Int {
                        StaticType::Int
                    } else {
                        StaticType::Either
                    }
                }
                Binary::Add | Binary::Subtract | Binary::Multiply | Binary::Divide => {
                    match (left.static_type(), right.static_type()) {
                        (StaticType::Int, StaticType::Int) => StaticType::Int,
                        (StaticType::Either, _) | (_, StaticType::Either) => StaticType::Either,
                        _ => StaticType::Float,
                    }
                }
            },
            Node::Interval { .. } => StaticType::Int,
            Node::Assign { kind, .. } => match kind {
                VariableKind::Int => StaticType::Int,
                VariableKind::Float => StaticType::Float,
            },
            Node::Read { trigger, .. } => trigger.value_type().into(),
            Node::Math { function, arguments } => match function {
                MathFunction::Floor | MathFunction::Ceiling => StaticType::Int,
                MathFunction::Absolute => arguments[0].static_type(),
                _ => StaticType::Float,
            },
            Node::IfElse {
                when_true, when_false, ..
            }
            | Node::Cond {
                when_true, when_false, ..
            } => {
                let chosen = when_true.static_type();
                if chosen == when_false.static_type() {
                    chosen
                } else {
                    StaticType::Either
                }
            }
            Node::Redirected { read, .. } => read.static_type(),
        }
    }

    /// Whether running it can change anything, or depends on when it runs. What is pure can be
    /// skipped once the answer is known, and nothing a character sees can tell.
    pub fn is_pure(&self) -> bool {
        match self {
            Node::Int(_) | Node::Float(_) => true,
            Node::Unary { operand, .. } => operand.is_pure(),
            Node::Binary { left, right, .. } => left.is_pure() && right.is_pure(),
            Node::Interval { value, low, high, .. } => value.is_pure() && low.is_pure() && high.is_pure(),
            Node::Assign { .. } => false,
            Node::Read { trigger, arguments } => trigger.is_pure() && arguments.iter().all(Node::is_pure),
            Node::Math { arguments, .. } => arguments.iter().all(Node::is_pure),
            Node::IfElse {
                condition,
                when_true,
                when_false,
            }
            | Node::Cond {
                condition,
                when_true,
                when_false,
            } => condition.is_pure() && when_true.is_pure() && when_false.is_pure(),
            Node::Redirected { argument, read, .. } => argument.as_deref().is_none_or(Node::is_pure) && read.is_pure(),
        }
    }

    /// The cell it reads, when reading one cell of the evaluator is all it does.
    pub(crate) fn cell(&self) -> Option<usize> {
        let Node::Read { trigger, arguments } = self else {
            return None;
        };
        match (trigger, arguments.as_slice()) {
            (Trigger::Variable, [Node::Int(index)]) if (0..cell::VARIABLE_COUNT as i32).contains(index) => {
                Some(cell::FIRST_VARIABLE + *index as usize)
            }
            (Trigger::SystemVariable, [Node::Int(index)])
                if (0..cell::SYSTEM_VARIABLE_COUNT as i32).contains(index) =>
            {
                Some(cell::FIRST_SYSTEM_VARIABLE + *index as usize)
            }
            (trigger, []) => trigger.cell(),
            _ => None,
        }
    }

    /// One test of one cell, for what comes to that: `ctrl`, `!ctrl`, `time = 5`,
    /// `var(3) > 2`, `stateno = [10, 20]`, `statetype != A`, `command = "x"`.
    pub(crate) fn cell_test(&self) -> Option<CellTest> {
        if let Some(cell) = self.cell() {
            return Some(CellTest {
                cell,
                range: IntegerRange::not_equal(0),
            });
        }
        match self {
            Node::Read { trigger, arguments } if arguments.is_empty() => trigger.cell_test(),
            Node::Unary {
                operator: UnaryOperator::LogicalNot,
                operand,
            } => {
                let test = operand.cell_test()?;
                Some(CellTest {
                    cell: test.cell,
                    range: test.range.negated(),
                })
            }
            Node::Binary { operator, left, right } => {
                let (Some(cell), Node::Int(number)) = (left.cell(), &**right) else {
                    return None;
                };
                Some(CellTest {
                    cell,
                    range: compared_with(*operator, *number)?,
                })
            }
            Node::Interval {
                value,
                low,
                high,
                low_open,
                high_open,
                negated,
            } => {
                let (Some(cell), Node::Int(low), Node::Int(high)) = (value.cell(), &**low, &**high) else {
                    return None;
                };
                let range = IntegerRange::interval(*low, *high, *low_open, *high_open);
                Some(CellTest {
                    cell,
                    range: if *negated { range.negated() } else { range },
                })
            }
            _ => None,
        }
    }

    /// How many values running it holds at once at most.
    pub(crate) fn stack_depth(&self) -> usize {
        match self {
            Node::Int(_) | Node::Float(_) => 1,
            Node::Unary { operand, .. } => operand.stack_depth(),
            Node::Binary { left, right, .. } => left.stack_depth().max(1 + right.stack_depth()),
            Node::Interval { value, low, high, .. } => value
                .stack_depth()
                .max(1 + low.stack_depth())
                .max(2 + high.stack_depth()),
            Node::Assign { index, value, .. } => index.stack_depth().max(1 + value.stack_depth()),
            Node::Read { arguments, .. } | Node::Math { arguments, .. } => arguments
                .iter()
                .enumerate()
                .map(|(place, argument)| place + argument.stack_depth())
                .max()
                .unwrap_or(1),
            Node::IfElse {
                condition,
                when_true,
                when_false,
            } => condition
                .stack_depth()
                .max(1 + when_true.stack_depth())
                .max(2 + when_false.stack_depth()),
            Node::Cond {
                condition,
                when_true,
                when_false,
            } => condition
                .stack_depth()
                .max(when_true.stack_depth())
                .max(when_false.stack_depth()),
            Node::Redirected { argument, read, .. } => {
                let held = argument.as_deref().map_or(0, Node::stack_depth);
                held.max(1) + read.stack_depth()
            }
        }
    }

    /// How many redirected `Cond`s it runs inside each other at most.
    pub(crate) fn redirection_depth(&self) -> usize {
        let deepest = |nodes: &[&Node]| nodes.iter().map(|node| node.redirection_depth()).max().unwrap_or(0);
        match self {
            Node::Int(_) | Node::Float(_) => 0,
            Node::Unary { operand, .. } => operand.redirection_depth(),
            Node::Binary { left, right, .. } => deepest(&[left, right]),
            Node::Interval { value, low, high, .. } => deepest(&[value, low, high]),
            Node::Assign { index, value, .. } => deepest(&[index, value]),
            Node::Read { arguments, .. } | Node::Math { arguments, .. } => {
                arguments.iter().map(Node::redirection_depth).max().unwrap_or(0)
            }
            Node::IfElse {
                condition,
                when_true,
                when_false,
            }
            | Node::Cond {
                condition,
                when_true,
                when_false,
            } => deepest(&[condition, when_true, when_false]),
            Node::Redirected { argument, read, .. } => {
                let inside = read.redirection_depth() + matches!(**read, Node::Cond { .. }) as usize;
                inside.max(argument.as_deref().map_or(0, Node::redirection_depth))
            }
        }
    }
}

/// The range an operator and a number on its right make, if it is a comparison.
pub(crate) fn compared_with(operator: BinaryOperator, number: i32) -> Option<IntegerRange> {
    use BinaryOperator as Binary;
    Some(match operator {
        Binary::Equal => IntegerRange::equal(number),
        Binary::NotEqual => IntegerRange::not_equal(number),
        Binary::Greater => IntegerRange::greater(number),
        Binary::GreaterOrEqual => IntegerRange::greater_or_equal(number),
        Binary::Less => IntegerRange::less(number),
        Binary::LessOrEqual => IntegerRange::less_or_equal(number),
        _ => return None,
    })
}
