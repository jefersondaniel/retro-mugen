//! [`RoleTruth`]: what a test of who plays comes to, for each answer a fight can give it.
//!
//! In a controller that asks who plays the enemy, `AILevel` answers with the level the computer
//! plays the player asked of at, from 1 to 8, and 0 for one a person plays. Anywhere else it
//! answers 0 of its own player, whoever plays it, which is our own rule (`who_plays`). A test
//! written with it is worked out here, at load, for every pair of answers of its own player and of
//! the enemy, so that a fight only looks its answer up. What can't be worked out for a pair, a test
//! that reads something else as well, is left unknown for it, never guessed. `enemy` and
//! `enemynear` are worked out with the same enemy, which they are where there is one: a test that
//! reads both says so, and is settled only where every enemy answers alike.

use mugen_expressions::{BinaryOperator, Node, Redirection, Trigger, UnaryOperator};

use crate::requirements::constant;

/// The highest level the computer plays a player at, as `Difficulty` counts them: 1 to
/// 8. A person's player is 0.
pub const HIGHEST_LEVEL: u8 = 8;
/// How many answers `AILevel` has: a person's, and each of the computer's levels.
pub const LEVEL_COUNT: usize = HIGHEST_LEVEL as usize + 1;
/// Every enemy level, one bit each.
const EVERY_ENEMY_LEVEL: u16 = (1 << LEVEL_COUNT) - 1;
/// The enemy `enemy` and `enemynear` read when they are given 0: the first, or the nearest.
const FIRST_ENEMY: f32 = 0.0;

/// What a test of who plays comes to: for each level of its own player, the levels of the
/// enemy it passes with, and those it is known for at all.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RoleTruth {
    /// By its own player's level, a bit for each enemy level it passes with.
    passes: [u16; LEVEL_COUNT],
    /// By its own player's level, a bit for each enemy level it is known for.
    known: [u16; LEVEL_COUNT],
    /// The enemies it asks who plays of: with both `enemy` and `enemynear`, what it comes to is
    /// known only where the two are one player, or two that answer alike.
    enemies_read: EnemiesRead,
}

impl Default for RoleTruth {
    fn default() -> Self {
        Self::ALWAYS
    }
}

impl RoleTruth {
    /// Nothing asked of who plays: it passes whoever plays.
    pub const ALWAYS: Self = Self {
        passes: [EVERY_ENEMY_LEVEL; LEVEL_COUNT],
        known: [EVERY_ENEMY_LEVEL; LEVEL_COUNT],
        enemies_read: EnemiesRead::NONE,
    };

    /// What `node`, a test that reads `AILevel` where it says who plays, comes to.
    pub(crate) fn of(node: &Node) -> Self {
        let mut truth = Self {
            passes: [0; LEVEL_COUNT],
            known: [0; LEVEL_COUNT],
            enemies_read: enemies_read(node),
        };
        for own in 0..LEVEL_COUNT {
            for enemy in 0..LEVEL_COUNT {
                let levels = Levels {
                    own: own as f32,
                    enemy: enemy as f32,
                };
                if let Some(value) = value_with(node, levels) {
                    truth.known[own] |= 1 << enemy;
                    truth.passes[own] |= ((value != 0.0) as u16) << enemy;
                }
            }
        }
        truth
    }

    /// This and `other` at once: it passes where both do, and is known where both are or where
    /// either is known to fail.
    pub fn and(self, other: Self) -> Self {
        let mut both = Self {
            enemies_read: self.enemies_read.or(other.enemies_read),
            ..self
        };
        for own in 0..LEVEL_COUNT {
            let fails = |truth: &Self| truth.known[own] & !truth.passes[own];
            both.passes[own] = self.passes[own] & other.passes[own];
            both.known[own] = (self.known[own] & other.known[own]) | fails(&self) | fails(&other);
        }
        both
    }

    /// What it comes to with its own player at `own` and the enemy at `enemy`: `None` where that
    /// isn't known, and for a level no fight answers.
    pub fn at(self, own: u8, enemy: u8) -> Option<bool> {
        let (own, enemy) = (own as usize, enemy as usize);
        if own >= LEVEL_COUNT || enemy >= LEVEL_COUNT {
            return None;
        }
        let bit = 1 << enemy;
        (self.known[own] & bit != 0).then_some(self.passes[own] & bit != 0)
    }

    /// Whether it reads who plays both of `enemy` and of `enemynear`, which may be two players.
    pub fn reads_two_enemies(self) -> bool {
        self.enemies_read.first && self.enemies_read.nearest
    }

    /// Whether it passes whoever plays: it asks nothing of it, as far as it goes.
    pub fn always(self) -> bool {
        self == Self::ALWAYS
    }

    /// Whether it is known to fail whoever plays.
    pub fn never(self) -> bool {
        self.passes.iter().all(|passes| *passes == 0) && self.known.iter().all(|known| *known == EVERY_ENEMY_LEVEL)
    }
}

/// Which enemies a test asks who plays of, by the redirections it reads that through.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
struct EnemiesRead {
    /// `enemy`, the fight's first enemy.
    first: bool,
    /// `enemynear`, the nearest.
    nearest: bool,
}

impl EnemiesRead {
    const NONE: Self = Self {
        first: false,
        nearest: false,
    };

    const fn or(self, other: Self) -> Self {
        Self {
            first: self.first || other.first,
            nearest: self.nearest || other.nearest,
        }
    }
}

/// Which enemies `node` asks who plays of, through the parts [`value_with`] works out.
fn enemies_read(node: &Node) -> EnemiesRead {
    match node {
        Node::Redirected { redirection, read, .. } => {
            let asks_who_plays = matches!(
                read.as_ref(),
                Node::Read {
                    trigger: Trigger::ComputerLevel,
                    ..
                }
            );
            EnemiesRead {
                first: asks_who_plays && *redirection == Redirection::Enemy,
                nearest: asks_who_plays && *redirection == Redirection::EnemyNear,
            }
        }
        Node::Unary { operand, .. } => enemies_read(operand),
        Node::Binary { left, right, .. } => enemies_read(left).or(enemies_read(right)),
        Node::Interval { value, .. } => enemies_read(value),
        _ => EnemiesRead::default(),
    }
}

/// The two answers a test of who plays is worked out with.
#[derive(Clone, Copy)]
struct Levels {
    own: f32,
    enemy: f32,
}

/// What `node` comes to with `levels`, as the fight works it out, when it reads nothing but
/// who plays and numbers. One side is enough to settle `&&` and `||` where it does.
fn value_with(node: &Node, levels: Levels) -> Option<f32> {
    let truth = |value: bool| Some(value as i32 as f32);
    match node {
        Node::Int(_) | Node::Float(_) => constant(node),
        Node::Read {
            trigger: Trigger::ComputerLevel,
            ..
        } => Some(levels.own),
        // Asked of its own side alone outside such a controller, it is 0 whoever plays.
        Node::Read {
            trigger: Trigger::AiLevel,
            ..
        } => Some(0.0),
        Node::Redirected {
            redirection,
            argument,
            read,
        } => {
            let is_who_plays = matches!(
                read.as_ref(),
                Node::Read {
                    trigger: Trigger::ComputerLevel,
                    ..
                }
            );
            let first = argument
                .as_deref()
                .is_none_or(|argument| constant(argument) == Some(FIRST_ENEMY));
            match redirection {
                // A root player is its own root, and a helper plays at its root's level.
                Redirection::Root if is_who_plays && argument.is_none() => Some(levels.own),
                Redirection::Enemy | Redirection::EnemyNear if is_who_plays && first => Some(levels.enemy),
                _ => None,
            }
        }
        Node::Unary { operator, operand } => {
            let value = value_with(operand, levels)?;
            match operator {
                UnaryOperator::LogicalNot => truth(value == 0.0),
                UnaryOperator::Negate => Some(-value),
                _ => None,
            }
        }
        Node::Binary { operator, left, right } => {
            let (left, right) = (value_with(left, levels), value_with(right, levels));
            use BinaryOperator as Operator;
            match operator {
                Operator::LogicalAnd if left == Some(0.0) || right == Some(0.0) => truth(false),
                Operator::LogicalOr if left.is_some_and(|left| left != 0.0) => truth(true),
                Operator::LogicalOr if right.is_some_and(|right| right != 0.0) => truth(true),
                _ => {
                    let (left, right) = (left?, right?);
                    match operator {
                        Operator::LogicalAnd => truth(left != 0.0 && right != 0.0),
                        Operator::LogicalOr => truth(left != 0.0 || right != 0.0),
                        Operator::Equal => truth(left == right),
                        Operator::NotEqual => truth(left != right),
                        Operator::Greater => truth(left > right),
                        Operator::GreaterOrEqual => truth(left >= right),
                        Operator::Less => truth(left < right),
                        Operator::LessOrEqual => truth(left <= right),
                        Operator::Add => Some(left + right),
                        Operator::Subtract => Some(left - right),
                        Operator::Multiply => Some(left * right),
                        _ => None,
                    }
                }
            }
        }
        Node::Interval {
            value,
            low,
            high,
            low_open,
            high_open,
            negated,
        } => {
            let (value, low, high) = (value_with(value, levels)?, constant(low)?, constant(high)?);
            let above = if *low_open { value > low } else { value >= low };
            let below = if *high_open { value < high } else { value <= high };
            truth((above && below) != *negated)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use mugen_expressions::{parse_expression, Names};

    use super::*;

    /// What `text`, read where `AILevel` says who plays, comes to.
    fn truth_of(text: &str) -> RoleTruth {
        let mut names = Names::default();
        names.tell_who_plays(true);
        RoleTruth::of(&parse_expression(text, &mut names).expect("it reads"))
    }

    #[test]
    fn a_test_of_who_plays_is_worked_out_for_every_pair_of_answers() {
        let between_people = truth_of("!AILevel && !(enemy, AILevel)");
        assert_eq!(between_people.at(0, 0), Some(true));
        assert_eq!(between_people.at(8, 0), Some(false), "the computer plays it");
        assert_eq!(between_people.at(0, 3), Some(false), "the computer plays the enemy");
        let against_the_computer = truth_of("enemynear, AILevel > 4");
        assert_eq!(against_the_computer.at(0, 5), Some(true));
        assert_eq!(against_the_computer.at(8, 4), Some(false));
        assert_eq!(truth_of("root, AILevel = [1, 8]").at(1, 0), Some(true));
    }

    #[test]
    fn what_reads_more_than_who_plays_is_unknown_where_it_decides() {
        let mixed = truth_of("AILevel || var(3)");
        assert_eq!(mixed.at(4, 0), Some(true), "settled by its player's level");
        assert_eq!(mixed.at(0, 0), None, "left to the variable");
        assert_eq!(truth_of("partner, AILevel").at(0, 0), None);
        assert_eq!(
            truth_of("enemy(1), AILevel").at(0, 0),
            None,
            "another enemy than the first"
        );
    }

    #[test]
    fn two_tests_at_once_pass_where_both_do_and_one_that_fails_settles_both() {
        let both = truth_of("AILevel > 0").and(truth_of("AILevel || var(3)"));
        assert_eq!(both.at(0, 0), Some(false), "the first fails, whatever the second is");
        assert_eq!(both.at(2, 0), Some(true));
        assert!(RoleTruth::ALWAYS.and(RoleTruth::ALWAYS).always());
        assert!(truth_of("AILevel && !AILevel").never());
    }

    #[test]
    fn a_test_of_who_plays_says_when_it_reads_two_enemies() {
        assert!(truth_of("(enemy, AILevel) = (enemynear, AILevel)").reads_two_enemies());
        assert!(!truth_of("!(enemy, AILevel) && !(enemy, AILevel = 8)").reads_two_enemies());
        let one_then_other = truth_of("!(enemy, AILevel)").and(truth_of("(enemynear, AILevel) > 2"));
        assert!(one_then_other.reads_two_enemies(), "two tests at once read both");
    }
}
