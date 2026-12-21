//! [`VariableTest`]: a test of one of a player's own variables against a number, as a way's
//! triggers write it, read so that whoever sees the variable can tell whether it holds.

use mugen_expressions::{BinaryOperator, Node, Trigger, UnaryOperator};

use crate::requirements::{constant, whole};
use crate::{OwnVariable, VariableKind};

/// How a variable is compared with the number of a [`VariableTest`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Comparison {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

impl Comparison {
    /// The comparison that holds of `b` and `a` where this one does of `a` and `b`.
    pub(crate) const fn swapped(self) -> Self {
        match self {
            Self::Less => Self::Greater,
            Self::LessOrEqual => Self::GreaterOrEqual,
            Self::Greater => Self::Less,
            Self::GreaterOrEqual => Self::LessOrEqual,
            same => same,
        }
    }

    pub(crate) const fn of(operator: BinaryOperator) -> Option<Self> {
        match operator {
            BinaryOperator::Equal => Some(Self::Equal),
            BinaryOperator::NotEqual => Some(Self::NotEqual),
            BinaryOperator::Less => Some(Self::Less),
            BinaryOperator::LessOrEqual => Some(Self::LessOrEqual),
            BinaryOperator::Greater => Some(Self::Greater),
            BinaryOperator::GreaterOrEqual => Some(Self::GreaterOrEqual),
            _ => None,
        }
    }

    /// Whether `value` compares with `against` this way.
    pub fn holds(self, value: f32, against: f32) -> bool {
        match self {
            Self::Equal => value == against,
            Self::NotEqual => value != against,
            Self::Less => value < against,
            Self::LessOrEqual => value <= against,
            Self::Greater => value > against,
            Self::GreaterOrEqual => value >= against,
        }
    }
}

/// A variable of its own player's, compared with a number: `var(10)`, which asks it to be other
/// than 0, `fvar(24) = 2`, `var(9) < 9997`.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct VariableTest {
    pub variable: OwnVariable,
    pub comparison: Comparison,
    /// The number it is compared with, as the fight compares numbers.
    pub value: f32,
}

/// Two tests are the same where they compare the same variable the same way with the same number,
/// bit for bit: what a catalog hashes the same on every host.
impl PartialEq for VariableTest {
    fn eq(&self, other: &Self) -> bool {
        self.variable == other.variable
            && self.comparison == other.comparison
            && self.value.to_bits() == other.value.to_bits()
    }
}

impl Eq for VariableTest {}

impl std::hash::Hash for VariableTest {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.variable.hash(state);
        self.comparison.hash(state);
        self.value.to_bits().hash(state);
    }
}

impl VariableTest {
    /// The test of the int variable at `index` being other than 0: a flag.
    pub const fn set(index: i32) -> Self {
        Self {
            variable: OwnVariable {
                kind: VariableKind::Int,
                index,
            },
            comparison: Comparison::NotEqual,
            value: 0.0,
        }
    }

    /// Whether it holds of its variable holding `value`.
    pub fn holds(&self, value: f32) -> bool {
        self.comparison.holds(value, self.value)
    }

    /// The test `node` is, where it compares one of its own player's variables, by a written
    /// index, with a number: `var(k) op n`, `n op var(k)`, or `!var(k)`.
    pub(crate) fn of(node: &Node) -> Option<Self> {
        match node {
            Node::Unary {
                operator: UnaryOperator::LogicalNot,
                operand,
            } => Some(Self {
                variable: variable_read(operand)?,
                comparison: Comparison::Equal,
                value: 0.0,
            }),
            Node::Binary { operator, left, right } => {
                let comparison = Comparison::of(*operator)?;
                match (variable_read(left), variable_read(right)) {
                    (Some(variable), None) => Some(Self {
                        variable,
                        comparison,
                        value: constant(right)?,
                    }),
                    (None, Some(variable)) => Some(Self {
                        variable,
                        comparison: comparison.swapped(),
                        value: constant(left)?,
                    }),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

/// The variable of its own player's `node` reads, by a written index, when that is all it is.
fn variable_read(node: &Node) -> Option<OwnVariable> {
    let Node::Read { trigger, arguments } = node else {
        return None;
    };
    let kind = match trigger {
        Trigger::Variable => VariableKind::Int,
        Trigger::FloatVariable => VariableKind::Float,
        Trigger::SystemVariable => VariableKind::SystemInt,
        Trigger::SystemFloatVariable => VariableKind::SystemFloat,
        _ => return None,
    };
    let index = arguments.first().and_then(constant).and_then(whole)?;
    Some(OwnVariable { kind, index })
}
