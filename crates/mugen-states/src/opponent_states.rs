//! What a way asks of the state number its opponent is in: `p2stateno = 7010`,
//! `enemy, stateno != [3000, 3999]`, `enemynear, stateno = 5 || enemynear, stateno = 6`.
//!
//! It is read and kept, and it decides nothing yet: a way that asks it is
//! [`unproven`](crate::Requirements::unproven) for it, as it was before it was read. What can't
//! be read is left unknown, with a short reason, never guessed.

use mugen_expressions::{BinaryOperator, Node, Redirection, Trigger, UnaryOperator};

use crate::requirements::constant;
use crate::StateRange;

/// The enemy `enemy` and `enemynear` read when they are given no number, and when they are
/// given 0: the first, or the nearest.
const FIRST_ENEMY: f32 = 0.0;
/// The most ranges one list of a condition keeps, apart from each other and in order. A way
/// that asks more is left unknown: what it asks is far more than any state code names, and
/// keeping it would cost the game's thread, where states compile.
pub const MOST_RANGES_OF_A_CONDITION: usize = 32;

/// How a trigger reads the opponent's state number. The three are kept apart: with two enemies
/// they may read different players.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum OpponentStateReader {
    /// `p2stateno`.
    P2StateNumber,
    /// `enemy, stateno`, or `enemy(0), stateno`.
    EnemyStateNumber,
    /// `enemynear, stateno`, or `enemynear(0), stateno`.
    EnemyNearStateNumber,
}

impl OpponentStateReader {
    pub const ALL: [Self; 3] = [Self::P2StateNumber, Self::EnemyStateNumber, Self::EnemyNearStateNumber];
}

/// What one way asks of the state number one [`OpponentStateReader`] reads: every test of it in
/// the way, together.
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct OpponentStateCondition {
    pub reader: OpponentStateReader,
    /// The states the opponent can be in, any of them: alternatives. Empty when any will do.
    pub in_states: Vec<StateRange>,
    /// The states it can't be in.
    pub not_in_states: Vec<StateRange>,
    /// Two lists it has to be in at once share no state, so no state passes.
    pub contradictory: bool,
}

impl OpponentStateCondition {
    fn new(reader: OpponentStateReader) -> Self {
        Self {
            reader,
            in_states: Vec::new(),
            not_in_states: Vec::new(),
            contradictory: false,
        }
    }

    /// Whether it names states the opponent has to be in.
    pub fn names_states(&self) -> bool {
        !self.in_states.is_empty() || self.contradictory
    }

    /// Whether an opponent in state `number` passes it.
    pub fn allows(&self, number: i32) -> bool {
        let allowed = !self.contradictory
            && (self.in_states.is_empty() || self.in_states.iter().any(|range| range.contains(number)));
        allowed && !self.not_in_states.iter().any(|range| range.contains(number))
    }

    /// The opponent in one of `ranges`, or out of all of them, beside what was asked already:
    /// two lists to be in at once keep only what both hold. False when a list is left with
    /// more than [`MOST_RANGES_OF_A_CONDITION`].
    fn add(&mut self, ranges: &[StateRange], negated: bool) -> bool {
        if negated {
            self.not_in_states.extend_from_slice(ranges);
            self.not_in_states = joined(std::mem::take(&mut self.not_in_states));
        } else if self.in_states.is_empty() && !self.contradictory {
            self.in_states = joined(ranges.to_vec());
            self.contradictory = self.in_states.is_empty();
        } else if !self.contradictory {
            let kept = common_to(&self.in_states, &joined(ranges.to_vec()));
            self.contradictory = kept.is_empty();
            self.in_states = kept;
        }
        self.in_states.len() <= MOST_RANGES_OF_A_CONDITION && self.not_in_states.len() <= MOST_RANGES_OF_A_CONDITION
    }

    /// This and `other`, of the same reader, both at once. False as [`add`](Self::add) says.
    fn and(&mut self, other: &Self) -> bool {
        let mut fits = true;
        if other.contradictory {
            self.contradictory = true;
            self.in_states.clear();
        } else if !other.in_states.is_empty() {
            fits &= self.add(&other.in_states, false);
        }
        fits & self.add(&other.not_in_states, true)
    }
}

/// `ranges` in order, apart from each other: those that overlap made one, and empty ones left
/// out. Those that only touch stay apart, as the states named one by one are told apart.
fn joined(mut ranges: Vec<StateRange>) -> Vec<StateRange> {
    ranges.retain(|range| range.low <= range.high);
    ranges.sort_unstable_by_key(|range| range.low);
    let mut joined: Vec<StateRange> = Vec::with_capacity(ranges.len());
    for range in ranges {
        match joined.last_mut() {
            Some(last) if range.low <= last.high => last.high = last.high.max(range.high),
            _ => joined.push(range),
        }
    }
    joined
}

/// The states both `first` and `second` hold, each in order and apart: in order and apart too,
/// and never more ranges than the two have together.
fn common_to(first: &[StateRange], second: &[StateRange]) -> Vec<StateRange> {
    let mut common = Vec::new();
    let (mut mine, mut theirs) = (0, 0);
    while let (Some(one), Some(other)) = (first.get(mine), second.get(theirs)) {
        let low = one.low.max(other.low);
        let high = one.high.min(other.high);
        if low <= high {
            common.push(StateRange { low, high });
        }
        // The one that ends first can share no more with the other's next.
        if one.high < other.high {
            mine += 1;
        } else {
            theirs += 1;
        }
    }
    common
}

/// Why a test of the opponent's state number wasn't read.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum OpponentStateUnread {
    /// It is compared with what isn't a whole number written as one.
    NotAWrittenNumber,
    /// It is compared by order, `<` or `>`, or by another operator than `=` and `!=`.
    OrderComparison,
    /// It is asked of an enemy other than the first, or of one whose number is worked out.
    AnotherEnemy,
    /// Alternatives joined by `||` read different players, or ask the opponent out of states.
    MixedAlternatives,
    /// It is part of another expression: an arithmetic, a choice, a test of something else in
    /// the same alternatives.
    InsideAnotherExpression,
    /// What the way asks comes to more than [`MOST_RANGES_OF_A_CONDITION`] ranges of states:
    /// nothing of what it asks of the opponent's state is kept.
    TooManyRanges,
}

impl OpponentStateUnread {
    /// A short reason, for whoever prints it.
    pub fn reason(self) -> &'static str {
        match self {
            Self::NotAWrittenNumber => "compared with what is not a written whole number",
            Self::OrderComparison => "compared by order",
            Self::AnotherEnemy => "asked of another enemy than the first",
            Self::MixedAlternatives => "alternatives of different readers, or out of states",
            Self::InsideAnotherExpression => "inside another expression",
            Self::TooManyRanges => "more ranges of states than are kept",
        }
    }
}

/// One test of the opponent's state number read from a trigger.
pub(crate) struct OpponentStateTest {
    pub reader: OpponentStateReader,
    pub ranges: Vec<StateRange>,
    /// It asks the opponent to be out of all of `ranges`.
    pub negated: bool,
}

/// What a way asks of its opponent's state number, as far as it was read.
#[derive(Clone, PartialEq, Eq, Debug, Default, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct OpponentStates {
    /// One for each reader the way tests, in the order they were met.
    pub conditions: Vec<OpponentStateCondition>,
    /// Why each test of it that wasn't read wasn't, each reason once.
    pub unread: Vec<OpponentStateUnread>,
}

impl OpponentStates {
    /// Whether the way asks anything of the opponent's state number, read or not.
    pub fn asks(&self) -> bool {
        !self.conditions.is_empty() || !self.unread.is_empty()
    }

    /// Whether some reader is asked to be in states the way names.
    pub fn names_states(&self) -> bool {
        self.conditions.iter().any(OpponentStateCondition::names_states)
    }

    /// What it asks of `reader`, when it asks it anything that was read.
    pub fn of(&self, reader: OpponentStateReader) -> Option<&OpponentStateCondition> {
        self.conditions.iter().find(|condition| condition.reader == reader)
    }

    /// One more test. False when it leaves the way unknown for asking more than is kept.
    pub(crate) fn add(&mut self, test: &OpponentStateTest) -> bool {
        if self.too_many() {
            return true;
        }
        let fits = self.condition_of(test.reader).add(&test.ranges, test.negated);
        if !fits {
            self.give_up();
        }
        fits
    }

    pub(crate) fn note_unread(&mut self, reason: OpponentStateUnread) {
        if !self.unread.contains(&reason) {
            self.unread.push(reason);
            self.unread.sort_unstable();
        }
    }

    /// This and `other` at once: what each reader is asked, together. False as
    /// [`add`](Self::add) says.
    pub(crate) fn and(&mut self, other: &Self) -> bool {
        for reason in &other.unread {
            self.note_unread(*reason);
        }
        if self.too_many() {
            self.conditions.clear();
            return other.too_many();
        }
        for condition in &other.conditions {
            if !self.condition_of(condition.reader).and(condition) {
                self.give_up();
                return false;
            }
        }
        true
    }

    /// Whether what it asks was given up for being more than is kept.
    fn too_many(&self) -> bool {
        self.unread.contains(&OpponentStateUnread::TooManyRanges)
    }

    fn give_up(&mut self) {
        self.conditions.clear();
        self.note_unread(OpponentStateUnread::TooManyRanges);
    }

    fn condition_of(&mut self, reader: OpponentStateReader) -> &mut OpponentStateCondition {
        let place = match self.conditions.iter().position(|condition| condition.reader == reader) {
            Some(place) => place,
            None => {
                self.conditions.push(OpponentStateCondition::new(reader));
                self.conditions.len() - 1
            }
        };
        &mut self.conditions[place]
    }
}

/// What `node`, a test that is one line or part of one joined by `&&`, asks of the opponent's
/// state number. `None` when it reads no opponent's state number at all; an error, with why,
/// when it reads one in a way that isn't understood.
pub(crate) fn opponent_state_test(node: &Node) -> Option<Result<OpponentStateTest, OpponentStateUnread>> {
    if !mentions_an_opponents_state_number(node) {
        return None;
    }
    Some(read_test(node))
}

fn read_test(node: &Node) -> Result<OpponentStateTest, OpponentStateUnread> {
    match node {
        Node::Binary {
            operator: BinaryOperator::LogicalOr,
            left,
            right,
        } => {
            let (mut left, right) = (read_test(left)?, read_test(right)?);
            if left.reader != right.reader || left.negated || right.negated {
                return Err(OpponentStateUnread::MixedAlternatives);
            }
            left.ranges.extend(right.ranges);
            Ok(left)
        }
        Node::Unary {
            operator: UnaryOperator::LogicalNot,
            operand,
        } => {
            let mut test = read_test(operand)?;
            test.negated = !test.negated;
            Ok(test)
        }
        Node::Binary { operator, left, right } => {
            let Some(reader) = reader_of(left)? else {
                return Err(OpponentStateUnread::InsideAnotherExpression);
            };
            let negated = match operator {
                BinaryOperator::Equal => false,
                BinaryOperator::NotEqual => true,
                _ => return Err(OpponentStateUnread::OrderComparison),
            };
            let number = whole_number(right)?;
            Ok(OpponentStateTest {
                reader,
                ranges: vec![StateRange {
                    low: number,
                    high: number,
                }],
                negated,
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
            let Some(reader) = reader_of(value)? else {
                return Err(OpponentStateUnread::InsideAnotherExpression);
            };
            // An open end at the last whole number there is leaves nothing in it.
            let low = whole_number(low)?.checked_add(*low_open as i32);
            let high = whole_number(high)?.checked_sub(*high_open as i32);
            let ranges = match (low, high) {
                (Some(low), Some(high)) if low <= high => vec![StateRange { low, high }],
                _ => Vec::new(),
            };
            Ok(OpponentStateTest {
                reader,
                ranges,
                negated: *negated,
            })
        }
        _ => Err(OpponentStateUnread::InsideAnotherExpression),
    }
}

/// Which reader `node` is, when it is one by itself. `None` for anything else; an error for an
/// enemy other than the first.
fn reader_of(node: &Node) -> Result<Option<OpponentStateReader>, OpponentStateUnread> {
    match node {
        Node::Read {
            trigger: Trigger::OpponentStateNumber,
            ..
        } => Ok(Some(OpponentStateReader::P2StateNumber)),
        Node::Redirected {
            redirection: redirection @ (Redirection::Enemy | Redirection::EnemyNear),
            argument,
            read,
        } if matches!(
            read.as_ref(),
            Node::Read {
                trigger: Trigger::StateNumber,
                ..
            }
        ) =>
        {
            let first = argument
                .as_deref()
                .is_none_or(|argument| constant(argument) == Some(FIRST_ENEMY));
            if !first {
                return Err(OpponentStateUnread::AnotherEnemy);
            }
            Ok(Some(match redirection {
                Redirection::Enemy => OpponentStateReader::EnemyStateNumber,
                _ => OpponentStateReader::EnemyNearStateNumber,
            }))
        }
        _ => Ok(None),
    }
}

/// A whole number written as one.
fn whole_number(node: &Node) -> Result<i32, OpponentStateUnread> {
    constant(node)
        .filter(|number| number.fract() == 0.0)
        .map(|number| number as i32)
        .ok_or(OpponentStateUnread::NotAWrittenNumber)
}

/// Whether `node` reads an opponent's state number anywhere in it.
pub(crate) fn mentions_an_opponents_state_number(node: &Node) -> bool {
    match node {
        Node::Int(_) | Node::Float(_) => false,
        Node::Read {
            trigger: Trigger::OpponentStateNumber,
            ..
        } => true,
        Node::Read { arguments, .. } | Node::Math { arguments, .. } => {
            arguments.iter().any(mentions_an_opponents_state_number)
        }
        Node::Unary { operand, .. } => mentions_an_opponents_state_number(operand),
        Node::Binary { left, right, .. } => {
            mentions_an_opponents_state_number(left) || mentions_an_opponents_state_number(right)
        }
        Node::Interval { value, low, high, .. } => [value, low, high]
            .iter()
            .any(|part| mentions_an_opponents_state_number(part)),
        Node::Assign { index, value, .. } => {
            mentions_an_opponents_state_number(index) || mentions_an_opponents_state_number(value)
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
        } => [condition, when_true, when_false]
            .iter()
            .any(|part| mentions_an_opponents_state_number(part)),
        Node::Redirected {
            redirection,
            argument,
            read,
        } => {
            let of_an_enemy = matches!(redirection, Redirection::Enemy | Redirection::EnemyNear)
                && matches!(
                    read.as_ref(),
                    Node::Read {
                        trigger: Trigger::StateNumber,
                        ..
                    }
                );
            of_an_enemy
                || argument.as_deref().is_some_and(mentions_an_opponents_state_number)
                || mentions_an_opponents_state_number(read)
        }
    }
}
