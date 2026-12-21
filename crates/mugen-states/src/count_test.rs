//! [`CountTest`]: a test of how many helpers or projectiles of its own a player has out, against
//! a number, as a way's triggers write it, read so that whoever sees them can tell whether it
//! holds.

use mugen_expressions::{Node, Trigger, UnaryOperator};

use crate::requirements::{constant, whole_id};
use crate::Comparison;

/// What a [`CountTest`] counts of its player's own.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Counted {
    /// Its helpers of the id, its helpers' own among them, as `NumHelper(id)` counts: every
    /// helper for 0.
    Helpers { id: i32 },
    /// Its projectiles, as `NumProj` counts.
    Projectiles,
    /// Its projectiles of the id, as `NumProjID(id)` counts.
    ProjectilesOfId { id: i32 },
}

/// How many of something of its own a player has out, compared with a number:
/// `NumHelper(1100) = 0`, `!NumProjID(5)`, `NumProj < 2`.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CountTest {
    pub counted: Counted,
    pub comparison: Comparison,
    /// The number it is compared with, as the fight compares numbers.
    pub value: f32,
}

/// Two tests are the same where they compare the same count the same way with the same number,
/// bit for bit: what a catalog hashes the same on every host.
impl PartialEq for CountTest {
    fn eq(&self, other: &Self) -> bool {
        self.counted == other.counted
            && self.comparison == other.comparison
            && self.value.to_bits() == other.value.to_bits()
    }
}

impl Eq for CountTest {}

impl std::hash::Hash for CountTest {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.counted.hash(state);
        self.comparison.hash(state);
        self.value.to_bits().hash(state);
    }
}

impl CountTest {
    /// Whether it holds of `count` out.
    pub fn holds(&self, count: u32) -> bool {
        self.comparison.holds(count as f32, self.value)
    }

    /// The test `node` is, where it compares a count of its own player's helpers or projectiles,
    /// by a written id, with a number: `count op n`, `n op count`, `!count`, or `count` by
    /// itself, which asks for one or more.
    pub(crate) fn of(node: &Node) -> Option<Self> {
        match node {
            Node::Unary {
                operator: UnaryOperator::LogicalNot,
                operand,
            } => Some(Self {
                counted: counted(operand)?,
                comparison: Comparison::Equal,
                value: 0.0,
            }),
            Node::Binary { operator, left, right } => {
                let comparison = Comparison::of(*operator)?;
                match (counted(left), counted(right)) {
                    (Some(counted), None) => Some(Self {
                        counted,
                        comparison,
                        value: constant(right)?,
                    }),
                    (None, Some(counted)) => Some(Self {
                        counted,
                        comparison: comparison.swapped(),
                        value: constant(left)?,
                    }),
                    _ => None,
                }
            }
            Node::Read { .. } => Some(Self {
                counted: counted(node)?,
                comparison: Comparison::NotEqual,
                value: 0.0,
            }),
            _ => None,
        }
    }
}

/// What of its own player's `node` counts, by a written id, when that is all it is. `NumHelper`
/// without an id, or with one of 0 or less, counts every helper, as 1.1's documentation says.
fn counted(node: &Node) -> Option<Counted> {
    let Node::Read { trigger, arguments } = node else {
        return None;
    };
    match trigger {
        Trigger::HelperCount => {
            let id = match arguments.first() {
                None => 0,
                Some(argument) => whole_id(argument)?.max(0),
            };
            Some(Counted::Helpers { id })
        }
        Trigger::ProjectileCount if arguments.is_empty() => Some(Counted::Projectiles),
        Trigger::ProjectileCountById => {
            let id = whole_id(arguments.first()?)?.max(0);
            Some(Counted::ProjectilesOfId { id })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use mugen_expressions::{parse_expression, Names};

    use super::*;

    fn test_of(text: &str) -> Option<CountTest> {
        CountTest::of(&parse_expression(text, &mut Names::default()).expect("it reads"))
    }

    #[test]
    fn a_count_of_its_own_helpers_or_projectiles_against_a_number_is_read() {
        let none_out = test_of("numhelper(1100) = 0").expect("read");
        assert_eq!(none_out.counted, Counted::Helpers { id: 1100 });
        assert!(none_out.holds(0) && !none_out.holds(1));
        let swapped = test_of("2 > numproj").expect("read");
        assert_eq!(swapped.counted, Counted::Projectiles);
        assert!(swapped.holds(1) && !swapped.holds(2));
        let not_out = test_of("!numprojid(7)").expect("read");
        assert!(not_out.holds(0) && !not_out.holds(1));
        assert!(test_of("numhelper").expect("read").holds(3), "any helper out");
        assert_eq!(test_of("numhelper(var(2)) = 0"), None, "an id worked out in the fight");
        assert_eq!(test_of("numhelper(5) = var(1)"), None);
        assert_eq!(test_of("numhelper(5) + numproj = 0"), None);
    }

    /// The number is worked out as the fight works it out: whole numbers divide as whole
    /// numbers, and what the fight can't work out is no test.
    #[test]
    fn the_number_a_count_is_compared_with_is_worked_out_as_the_fight_does() {
        let one = test_of("numhelper = (3 / 2)").expect("read");
        assert!(one.holds(1) && !one.holds(2), "3 / 2 is 1 between whole numbers");
        let fraction = test_of("numproj < 3.0 / 2").expect("read");
        assert!(fraction.holds(1) && !fraction.holds(2));
        assert_eq!(test_of("numhelper = 1 / 0"), None, "bottom");
    }
}
