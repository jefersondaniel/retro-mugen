//! [`Node::possible_values`]: the ints an expression can come to, from how it is written, before
//! it runs.

use std::ops::RangeInclusive;

use crate::node_analysis::StaticType;
use crate::{BinaryOperator, Node, UnaryOperator};

/// How many separate ranges are kept before they are taken as the one range holding them all.
const MOST_RANGES: usize = 8;

/// What a failed value comes to: every operator counts it as 0, and so does making it an int.
const FAILED: i64 = 0;

/// The ints an expression can come to, as far as its form says: one or more ranges, in order,
/// apart from each other.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PossibleValues {
    ranges: Vec<RangeInclusive<i32>>,
}

impl PossibleValues {
    pub fn ranges(&self) -> &[RangeInclusive<i32>] {
        &self.ranges
    }

    pub fn contains(&self, value: i32) -> bool {
        self.ranges.iter().any(|range| range.contains(&value))
    }
}

/// Ranges as wide ints, so that arithmetic on two ints can't overflow them.
#[derive(Clone, PartialEq, Debug)]
struct Values {
    ranges: Vec<(i64, i64)>,
}

impl Values {
    fn exactly(value: i64) -> Self {
        Self {
            ranges: vec![(value, value)],
        }
    }

    /// 0 or 1: what a comparison, a logical operator or an interval test comes to.
    fn truth() -> Self {
        Self { ranges: vec![(0, 1)] }
    }

    fn single(&self) -> Option<i64> {
        match self.ranges[..] {
            [(low, high)] if low == high => Some(low),
            _ => None,
        }
    }

    /// Every range `apply` makes of a range of each, sorted and joined. `None` when one reaches
    /// past what an int holds: the arithmetic would have wrapped.
    fn combine(&self, other: &Self, apply: impl Fn((i64, i64), (i64, i64)) -> (i64, i64)) -> Option<Self> {
        let mut ranges = Vec::with_capacity(self.ranges.len() * other.ranges.len());
        for &left in &self.ranges {
            for &right in &other.ranges {
                ranges.push(apply(left, right));
            }
        }
        Self { ranges }.normalized()
    }

    fn with(mut self, other: Self) -> Option<Self> {
        self.ranges.extend(other.ranges);
        self.normalized()
    }

    fn normalized(mut self) -> Option<Self> {
        let ints = i64::from(i32::MIN)..=i64::from(i32::MAX);
        if self
            .ranges
            .iter()
            .any(|(low, high)| !ints.contains(low) || !ints.contains(high))
        {
            return None;
        }
        self.ranges.sort_unstable();
        let mut joined: Vec<(i64, i64)> = Vec::with_capacity(self.ranges.len());
        for (low, high) in self.ranges {
            match joined.last_mut() {
                Some(last) if low <= last.1 + 1 => last.1 = last.1.max(high),
                _ => joined.push((low, high)),
            }
        }
        if joined.len() > MOST_RANGES {
            let whole = (joined[0].0, joined[joined.len() - 1].1);
            joined = vec![whole];
        }
        Some(Self { ranges: joined })
    }
}

/// The lowest and highest of four products.
fn spread(values: [i64; 4]) -> (i64, i64) {
    (
        values.into_iter().min().unwrap_or_default(),
        values.into_iter().max().unwrap_or_default(),
    )
}

impl Node {
    /// The ints the expression can come to, when how it is written bounds them: int numbers,
    /// sums, differences, products and divisions by a fixed number of bounded int parts,
    /// comparisons and logical operators (0 or 1), and `ifelse` and `cond` (either branch, and 0
    /// for a `cond` whose test can fail, as it then fails). A part that fails counts as 0 in what
    /// holds it. `None` when something leaves it open: a value read (a
    /// variable, a trigger's answer), a float, which can't be followed exactly through its
    /// rounding, or anything else.
    pub fn possible_values(&self) -> Option<PossibleValues> {
        let values = self.values()?;
        Some(PossibleValues {
            ranges: values
                .ranges
                .into_iter()
                .map(|(low, high)| low as i32..=high as i32)
                .collect(),
        })
    }

    fn values(&self) -> Option<Values> {
        match self {
            Node::Int(value) => Some(Values::exactly(i64::from(*value))),
            Node::Unary {
                operator: UnaryOperator::Negate,
                operand,
            } => Values {
                ranges: operand
                    .values()?
                    .ranges
                    .iter()
                    .map(|&(low, high)| (-high, -low))
                    .collect(),
            }
            .normalized(),
            Node::Unary {
                operator: UnaryOperator::LogicalNot,
                ..
            }
            | Node::Interval { .. } => Some(Values::truth()),
            Node::Binary { operator, left, right } => binary_values(*operator, left, right),
            // A failed test counts as 0, so `ifelse` gives its second branch.
            Node::IfElse {
                when_true, when_false, ..
            } => when_true.values()?.with(when_false.values()?),
            // A `cond` whose test fails fails as a whole.
            Node::Cond {
                condition,
                when_true,
                when_false,
            } => {
                let either = when_true.values()?.with(when_false.values()?)?;
                if condition.can_fail() {
                    either.with(Values::exactly(FAILED))
                } else {
                    Some(either)
                }
            }
            _ => None,
        }
    }

    /// Whether the expression can fail as a whole. Operators count a failed value as 0, so only
    /// what reads, divides, takes a remainder or power, works on bits (a float there fails), adds,
    /// subtracts or multiplies a float (a result that isn't a number fails), tests an interval,
    /// takes the not of what can fail, or chooses what can fail or by a `cond` test that can,
    /// can. Any other form counts as one that can.
    fn can_fail(&self) -> bool {
        match self {
            Node::Int(_) | Node::Float(_) => false,
            // `~` on a float fails, and the not of a failed value stays failed.
            Node::Unary { operator, operand } => match operator {
                UnaryOperator::BitNot => true,
                UnaryOperator::LogicalNot => operand.can_fail(),
                UnaryOperator::Negate => false,
            },
            Node::Binary {
                operator: BinaryOperator::Add | BinaryOperator::Subtract | BinaryOperator::Multiply,
                left,
                right,
            } => left.static_type() != StaticType::Int || right.static_type() != StaticType::Int,
            // Dividing by 0, `%` or `**` can fail, and so can `&`, `|` and `^` on a float.
            Node::Binary { operator, .. } => !matches!(
                operator,
                BinaryOperator::Greater
                    | BinaryOperator::GreaterOrEqual
                    | BinaryOperator::Less
                    | BinaryOperator::LessOrEqual
                    | BinaryOperator::Equal
                    | BinaryOperator::NotEqual
                    | BinaryOperator::LogicalAnd
                    | BinaryOperator::LogicalXor
                    | BinaryOperator::LogicalOr
            ),
            Node::IfElse {
                when_true, when_false, ..
            } => when_true.can_fail() || when_false.can_fail(),
            Node::Cond {
                condition,
                when_true,
                when_false,
            } => condition.can_fail() || when_true.can_fail() || when_false.can_fail(),
            _ => true,
        }
    }
}

fn binary_values(operator: BinaryOperator, left: &Node, right: &Node) -> Option<Values> {
    use BinaryOperator::*;
    match operator {
        Greater | GreaterOrEqual | Less | LessOrEqual | Equal | NotEqual | LogicalAnd | LogicalXor | LogicalOr => {
            Some(Values::truth())
        }
        Add | Subtract | Multiply | Divide => {
            let (left, right) = (left.values()?, right.values()?);
            match operator {
                Add => left.combine(&right, |(a, b), (c, d)| (a + c, b + d)),
                Subtract => left.combine(&right, |(a, b), (c, d)| (a - d, b - c)),
                Multiply => left.combine(&right, |(a, b), (c, d)| spread([a * c, a * d, b * c, b * d])),
                // Only by a fixed number other than 0. An int division rounds toward 0, which
                // keeps the order of what it divides.
                _ => {
                    let divisor = right.single().filter(|&divisor| divisor != 0)?;
                    let ends = |(low, high): (i64, i64)| {
                        let (low, high) = (low / divisor, high / divisor);
                        (low.min(high), low.max(high))
                    };
                    Values {
                        ranges: left.ranges.iter().copied().map(ends).collect(),
                    }
                    .normalized()
                }
            }
        }
        Modulo | Power | BitAnd | BitXor | BitOr => None,
    }
}

#[cfg(test)]
mod tests {
    use crate::{parse_expression, Names};

    /// The ranges `text` can come to.
    fn possible(text: &str) -> Option<Vec<std::ops::RangeInclusive<i32>>> {
        let mut names = Names::default();
        let values = parse_expression(text, &mut names).unwrap().possible_values()?;
        Some(values.ranges().to_vec())
    }

    #[test]
    fn an_int_is_itself() {
        assert_eq!(possible("60"), Some(vec![60..=60]));
        assert_eq!(possible("-1"), Some(vec![-1..=-1]));
    }

    #[test]
    fn comparisons_add_0_or_1() {
        assert_eq!(possible("60 + (sysvar(1) > 5) + (sysvar(1) > 14)"), Some(vec![60..=62]));
        assert_eq!(possible("8 + (time = [1, 5])"), Some(vec![8..=9]));
        assert_eq!(possible("10 + !ctrl"), Some(vec![10..=11]));
    }

    #[test]
    fn either_branch_of_a_choice_and_0_when_a_conds_test_can_fail() {
        assert_eq!(possible("ifelse(teamside = 2, 207, 206)"), Some(vec![206..=207]));
        assert_eq!(possible("ifelse(1, 30, 10 * 4)"), Some(vec![30..=30, 40..=40]));
        assert_eq!(possible("ifelse(1 / 0, 10, 20)"), Some(vec![10..=10, 20..=20]));
        assert_eq!(possible("cond(teamside = 2, 10, 20)"), Some(vec![10..=10, 20..=20]));
        assert_eq!(possible("cond(1 / 0, 10, 20)"), Some(vec![0..=0, 10..=10, 20..=20]));
        assert_eq!(possible("cond(time, 10, 20)"), Some(vec![0..=0, 10..=10, 20..=20]));
    }

    #[test]
    fn a_failed_part_counts_as_0_in_what_holds_it() {
        assert_eq!(possible("5 + cond(1 / 0, 10, 20)"), Some(vec![5..=5, 15..=15, 25..=25]));
        assert_eq!(possible("5 + cond(~1.0, 10, 20)"), Some(vec![5..=5, 15..=15, 25..=25]));
        assert_eq!(possible("cond(1.0 & 1, 10, 20)"), Some(vec![0..=0, 10..=10, 20..=20]));
    }

    #[test]
    fn int_division_rounds_toward_0() {
        assert_eq!(possible("(5 / 2) * 2"), Some(vec![4..=4]));
        assert_eq!(possible("(-5 / 2)"), Some(vec![-2..=-2]));
        assert_eq!(possible("(10 + (time > 1)) / 2"), Some(vec![5..=5]));
    }

    #[test]
    fn a_value_read_a_float_or_anything_else_leaves_it_open() {
        assert_eq!(possible("var(50)"), None);
        assert_eq!(possible("7600 + root, ailevel"), None);
        assert_eq!(possible("ifelse(var(1), 3, var(2))"), None);
        assert_eq!(possible("5 / (time > 2)"), None, "a divisor that can be 0");
        assert_eq!(possible("(16777216.0 + 1.0) - 16777216.0"), None, "f32 rounding");
        assert_eq!(possible("2.5"), None);
        assert_eq!(possible("abs(-3)"), None);
        assert_eq!(possible("2147483647 + 1"), None, "it would wrap");
    }
}
