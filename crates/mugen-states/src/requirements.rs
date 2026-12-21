//! [`Requirements`]: what a controller's triggers ask for, as far as the way they are written
//! proves it.
//!
//! Triggers are read as trees, before they are compiled, and only a small set of plain tests is
//! understood: commands, the player's own state type, control, power, state number and time,
//! whether its move touched, how near or far the opponent is, and that the round is fought.
//! Anything else leaves the way marked [`unproven`](Requirements::unproven): it may still pass,
//! and nobody can say from reading it. Nothing here runs a trigger, so nothing draws a random
//! number or writes a variable.

use mugen_commands::CommandNeed;
use mugen_expressions::{
    Axis, BinaryOperator, Node, Redirection, StateType, Trigger, TriggerLine, UnaryOperator, Value,
};

use crate::opponent_states::{opponent_state_test, OpponentStates};
use crate::{CountTest, RoleTruth, VariableKind, VariableTest};

/// The group of `triggerall` lines.
const ALL_GROUPS: u16 = 0;
/// How many ways one controller is split into at most, when its lines offer commands as
/// alternatives. Past it the rest are left out.
const MOST_WAYS: usize = 16;

/// The id written among [`Requirements::explods`] for an explod asked about in a way that
/// isn't read: no controller makes an explod with it.
const EXPLOD_NOT_READ: i32 = i32::MIN;

/// What `RoundState` answers while the round is fought, by the trigger's documentation: 0 and 1
/// come before the fight, 3 and 4 after it.
const ROUND_FOUGHT: f32 = 2.0;

/// A set of state types.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StateTypes {
    bits: u8,
}

impl StateTypes {
    pub const NONE: Self = Self { bits: 0 };
    pub const ALL: Self = Self { bits: 0b1111 };

    pub const fn only(state_type: StateType) -> Self {
        Self {
            bits: 1 << state_type as u8,
        }
    }

    pub const fn contains(self, state_type: StateType) -> bool {
        self.bits & (1 << state_type as u8) != 0
    }

    pub const fn is_empty(self) -> bool {
        self.bits == 0
    }

    pub const fn union(self, other: Self) -> Self {
        Self {
            bits: self.bits | other.bits,
        }
    }

    pub const fn intersection(self, other: Self) -> Self {
        Self {
            bits: self.bits & other.bits,
        }
    }

    /// Every state type this set doesn't hold.
    pub const fn inverse(self) -> Self {
        Self {
            bits: !self.bits & Self::ALL.bits,
        }
    }

    /// One bit a state type, in the order [`StateType`] lists them.
    pub const fn bits(self) -> u8 {
        self.bits
    }

    pub const fn from_bits(bits: u8) -> Self {
        Self {
            bits: bits & Self::ALL.bits,
        }
    }
}

/// State numbers from `low` to `high`, both included.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StateRange {
    pub low: i32,
    pub high: i32,
}

impl StateRange {
    #[inline]
    pub fn contains(self, number: i32) -> bool {
        (self.low..=self.high).contains(&number)
    }
}

/// How a distance to the opponent is measured.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum DistanceMeasure {
    /// From the front of one body to the front of the other, as `P2BodyDist` measures it: 0
    /// where they touch.
    #[default]
    BetweenBodies,
    /// From one player's axis to the other's, as `P2Dist` measures it.
    BetweenAxes,
}

/// A variable of a player's own, by its kind and its index.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct OwnVariable {
    pub kind: VariableKind,
    pub index: i32,
}

/// One way a controller's triggers pass: its `triggerall` lines and the lines of one group.
#[derive(Clone, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Requirements {
    /// The commands that have to be true, and those that have to be false.
    pub commands: Vec<CommandNeed>,
    /// The state types the player can be in.
    pub state_types: StateTypes,
    /// `Some(true)` when it needs control, `Some(false)` when it must have none.
    pub control: Option<bool>,
    /// The least power it needs.
    pub least_power: i32,
    /// The states it can be in. Empty when any will do.
    pub in_states: Vec<StateRange>,
    /// The states it can't be in.
    pub not_in_states: Vec<StateRange>,
    /// Its move has to have touched the opponent, hit or guarded.
    pub after_contact: bool,
    /// The least `Time` of its state.
    pub least_time: i32,
    /// The most the opponent's horizontal distance can be, in the character's own
    /// coordinates, measured as [`distance_measure`](Self::distance_measure) says. Signed as
    /// the triggers answer: less than 0 is behind.
    pub opponent_within: Option<f32>,
    /// The least the opponent's horizontal distance can be, measured the same way.
    pub opponent_beyond: Option<f32>,
    /// How both of those are measured. One way asking of both measures has the second unread.
    pub distance_measure: DistanceMeasure,
    /// The variables that have to be other than 0, which [`MoveAnalysis`](crate::MoveAnalysis)
    /// replaces by what sets them, when it can tell.
    pub flags: Vec<i32>,
    /// The explods, by the id they are made with, of which one has to be out.
    /// [`MoveAnalysis`](crate::MoveAnalysis) replaces each by the commands that make it, when
    /// it can tell: some characters read their buttons this way, an explod standing for
    /// "this was pressed a moment ago".
    pub explods: Vec<i32>,
    /// The helpers, by id, that some of `commands` were asked of: `Helper(id), command =
    /// "x"`. A helper that reads its player's buttons hears the player's commands, with
    /// forward and back as the helper faces, which may not be as its player does.
    pub through_helpers: Vec<i32>,
    /// It asks for something that isn't understood, so it may pass or not.
    pub unproven: bool,
    /// It asks something of its player's power that isn't understood: what it needs is
    /// unknown, which isn't nothing.
    pub power_unread: bool,
    /// It asks whether the computer plays, which is how a character's own decisions are told
    /// from its moves.
    pub asks_who_plays: bool,
    /// It asks who plays in a controller that is told, one that asks of the enemy: what
    /// it comes to is the fight's to say, by who plays each side, and no fight between two people
    /// shows it.
    pub asks_what_kind_of_fight: bool,
    /// It is unproven for something other than a test of the opponent's state number that was
    /// read into [`opponent_states`](Self::opponent_states): what stays unproven once the fight
    /// decides that test. A way [`unproven`](Self::unproven) and not this is unproven for that
    /// test alone.
    pub unproven_otherwise: bool,
    /// What it asks of the state number its opponent is in, as far as that was read. It decides
    /// nothing yet: a way that asks it is [`unproven`](Self::unproven), as it was before.
    pub opponent_states: OpponentStates,
    /// It passes whenever its player has control, and asks something that isn't read when it
    /// has none: `ctrl || stateno = 100`. Not [`unproven`](Self::unproven) for that alone.
    pub unread_without_control: bool,
    /// It asks something of the opponent's state type or move type. Nothing here reads that,
    /// and it doesn't make the way unproven: the opponent is seen in the fight. It may pass or
    /// not, whatever else holds.
    pub asks_of_the_opponents_state: bool,
    /// It asks that the round be fought (`RoundState = 2`), which is read as nothing more to
    /// ask: a way is only ever weighed while the round is fought, when a computer player
    /// plays. It is no more than that, and holds nowhere else.
    pub while_the_round_is_fought: bool,
    /// What its tests of who plays come to, where `AILevel` says who plays: for
    /// each answer the fight can give its own player and the enemy. It passes whoever plays
    /// when it asks nothing of that.
    pub roles: RoleTruth,
    /// Its tests of variables whose writes depend on who plays, which
    /// [`MoveAnalysis`](crate::MoveAnalysis) moves here from `flags` and `variable_tests`: what
    /// such a variable holds is what the fight wrote, a flag set once among it, which no reading
    /// of who plays now undoes. Whether each holds is its player's own to see in the fight, as a
    /// person knows the mode their character is in.
    pub role_tests: Vec<VariableTest>,
    /// Its tests that aren't read otherwise and that compare one of its own player's variables
    /// with a number. Unproven as anything unread is, until a variable's writes are found to
    /// depend on who plays.
    pub variable_tests: Vec<VariableTest>,
    /// The variables of its own player that its other tests that aren't read read.
    pub variables_read: Vec<OwnVariable>,
    /// Its tests of how many helpers or projectiles of its own its player has out: what its
    /// player sees on the screen, read where it decides as its power is.
    pub count_tests: Vec<CountTest>,
    /// It asks who plays in a way nothing here settles: through a variable, an explod or a
    /// helper shown to be written by who plays, read in a way that isn't followed.
    pub role_unresolved: bool,
    /// Some of what it leaves unread is the opponent's that the screen doesn't show: one of its
    /// variables, or a command it holds. It is [unproven](Self::unproven) as anything unread is.
    pub reads_the_opponents_unseen: bool,
    /// It can never pass for a player the fight answers `AILevel` 0 for.
    never_passes: bool,
}

impl Default for Requirements {
    fn default() -> Self {
        Self {
            commands: Vec::new(),
            state_types: StateTypes::ALL,
            control: None,
            least_power: 0,
            in_states: Vec::new(),
            not_in_states: Vec::new(),
            after_contact: false,
            least_time: 0,
            opponent_within: None,
            opponent_beyond: None,
            distance_measure: DistanceMeasure::BetweenBodies,
            flags: Vec::new(),
            explods: Vec::new(),
            through_helpers: Vec::new(),
            unproven: false,
            unproven_otherwise: false,
            opponent_states: OpponentStates::default(),
            power_unread: false,
            asks_who_plays: false,
            asks_what_kind_of_fight: false,
            unread_without_control: false,
            asks_of_the_opponents_state: false,
            while_the_round_is_fought: false,
            roles: RoleTruth::ALWAYS,
            role_tests: Vec::new(),
            variable_tests: Vec::new(),
            variables_read: Vec::new(),
            count_tests: Vec::new(),
            role_unresolved: false,
            reads_the_opponents_unseen: false,
            never_passes: false,
        }
    }
}

/// Every way a controller's triggers pass, and whether there were more than are kept.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct ReadWays {
    pub ways: Vec<Requirements>,
    /// Some ways were left out for there being too many: what they ask isn't known, and
    /// they may pass where none of those kept does.
    pub more_than_kept: bool,
}

impl Requirements {
    /// Every way `lines` pass: one for each group, with the `triggerall` lines in each, and
    /// more where a line offers one command or another. Ways that can't pass are left out.
    pub fn ways_of(lines: &[TriggerLine]) -> Vec<Self> {
        Self::ways_read(lines).ways
    }

    /// [`ways_of`](Self::ways_of), saying too whether some were left out for there being
    /// more than are kept.
    pub fn ways_read(lines: &[TriggerLine]) -> ReadWays {
        let mut cut = false;
        let mut shared = vec![Self::default()];
        for line in lines.iter().filter(|line| line.group == ALL_GROUPS) {
            shared = add_to_each(shared, &line.node, line.node.is_pure(), &mut cut);
        }
        let mut groups: Vec<u16> = lines.iter().map(|line| line.group).collect();
        groups.retain(|group| *group != ALL_GROUPS);
        groups.sort_unstable();
        groups.dedup();
        let mut ways = Vec::new();
        for group in groups {
            let mut of_group = shared.clone();
            for line in lines.iter().filter(|line| line.group == group) {
                of_group = add_to_each(of_group, &line.node, line.node.is_pure(), &mut cut);
            }
            ways.extend(of_group.into_iter().map(Self::settled));
        }
        ways.retain(|way| !way.never_passes && !way.state_types.is_empty());
        cut |= ways.len() > MOST_WAYS;
        ways.truncate(MOST_WAYS);
        ReadWays {
            ways,
            more_than_kept: cut,
        }
    }

    /// Marks it unproven for something other than a test of the opponent's state number that
    /// was read.
    pub(crate) fn mark_unproven(&mut self) {
        self.unproven = true;
        self.unproven_otherwise = true;
    }

    /// Whether it is the same as `other`, but for what was read of the opponent's state
    /// number: as ways were told apart before that was read.
    pub(crate) fn same_but_for_the_opponents_state(&self, other: &Self) -> bool {
        let without = |way: &Self| Self {
            unproven_otherwise: false,
            opponent_states: OpponentStates::default(),
            ..way.clone()
        };
        without(self) == without(other)
    }

    /// Whether it names a command that has to be true.
    pub fn wants_a_command(&self) -> bool {
        self.commands.iter().any(|need| need.wanted)
    }

    /// Whether a player in state `number` can be in one of the states it asks for.
    pub fn allows_state(&self, number: i32) -> bool {
        let allowed = self.in_states.is_empty() || self.in_states.iter().any(|range| range.contains(number));
        allowed && !self.not_in_states.iter().any(|range| range.contains(number))
    }

    /// Both this and `other` at once. `None` when they can't both pass.
    pub fn and(&self, other: &Self) -> Option<Self> {
        let mut both = self.clone();
        both.commands.extend(other.commands.iter().copied());
        both.state_types = both.state_types.intersection(other.state_types);
        both.control = match (both.control, other.control) {
            (Some(mine), Some(theirs)) if mine != theirs => return None,
            (mine, theirs) => mine.or(theirs),
        };
        both.least_power = both.least_power.max(other.least_power);
        if !other.in_states.is_empty() {
            if both.in_states.is_empty() {
                both.in_states = other.in_states.clone();
            } else {
                // Two lists of states: kept as unproven rather than worked out.
                both.mark_unproven();
            }
        }
        both.not_in_states.extend(other.not_in_states.iter().copied());
        both.after_contact |= other.after_contact;
        both.least_time = both.least_time.max(other.least_time);
        if !both.add_distance(other.distance_measure, other.opponent_beyond, other.opponent_within) {
            // A distance between bodies and one between axes: the second stays unread.
            both.mark_unproven();
        }
        both.flags.extend(other.flags.iter().copied());
        both.explods.extend(other.explods.iter().copied());
        both.through_helpers.extend(other.through_helpers.iter().copied());
        both.unproven |= other.unproven;
        both.unproven_otherwise |= other.unproven_otherwise;
        if !both.opponent_states.and(&other.opponent_states) {
            // More than is kept: what the two ask of the opponent's state is left unknown.
            both.mark_unproven();
        }
        both.power_unread |= other.power_unread;
        both.asks_who_plays |= other.asks_who_plays;
        both.asks_what_kind_of_fight |= other.asks_what_kind_of_fight;
        both.unread_without_control |= other.unread_without_control;
        both.asks_of_the_opponents_state |= other.asks_of_the_opponents_state;
        both.while_the_round_is_fought |= other.while_the_round_is_fought;
        both.roles = both.roles.and(other.roles);
        both.role_tests.extend(other.role_tests.iter().copied());
        both.variable_tests.extend(other.variable_tests.iter().copied());
        both.variables_read.extend(other.variables_read.iter().copied());
        both.count_tests.extend(other.count_tests.iter().copied());
        both.role_unresolved |= other.role_unresolved;
        both.reads_the_opponents_unseen |= other.reads_the_opponents_unseen;
        if both.roles.never() {
            return None;
        }
        let both = both.settled();
        (!both.state_types.is_empty()).then_some(both)
    }

    /// Whether it asks how far the opponent is, in either direction.
    pub fn asks_a_distance(&self) -> bool {
        self.opponent_within.is_some() || self.opponent_beyond.is_some()
    }

    /// The opponent's distance asked to be no less than `least` and no more than `most`,
    /// measured as `measure` says, beside what was asked already. False, with nothing taken,
    /// when what was asked already is measured the other way: the two are kept apart.
    fn add_distance(&mut self, measure: DistanceMeasure, least: Option<f32>, most: Option<f32>) -> bool {
        if least.is_none() && most.is_none() {
            return true;
        }
        if self.asks_a_distance() && self.distance_measure != measure {
            return false;
        }
        self.distance_measure = measure;
        self.opponent_beyond = match (self.opponent_beyond, least) {
            (Some(mine), Some(theirs)) => Some(mine.max(theirs)),
            (mine, theirs) => mine.or(theirs),
        };
        self.opponent_within = match (self.opponent_within, most) {
            (Some(mine), Some(theirs)) => Some(mine.min(theirs)),
            (mine, theirs) => mine.or(theirs),
        };
        true
    }

    /// What control or something else comes to once all its lines are in: with control asked
    /// for, it passes as control does; with none asked for, what else it asks is all there is,
    /// and that isn't read.
    fn settled(mut self) -> Self {
        if self.unread_without_control {
            match self.control {
                Some(true) => self.unread_without_control = false,
                Some(false) => {
                    self.unread_without_control = false;
                    self.mark_unproven();
                }
                None => {}
            }
        }
        self
    }

    /// One more test, which every other has to pass with. `line_is_pure` says whether the
    /// whole line it was written in changes nothing as it is worked out.
    fn add(&mut self, node: &Node, line_is_pure: bool) {
        self.asks_of_the_opponents_state |= mentions(node, |trigger| {
            matches!(
                trigger,
                Trigger::OpponentStateType { .. } | Trigger::OpponentMoveType { .. }
            )
        });
        if let Some(number) = constant(node) {
            // `trigger1 = 1` asks nothing, and `trigger1 = 0` never passes.
            self.never_passes |= number == 0.0;
            return;
        }
        if mentions(node, |trigger| trigger == Trigger::AiLevel) {
            self.asks_who_plays = true;
            // No player is told the computer plays it, so the test is whatever it is at 0.
            match truth_for_a_person(node) {
                Some(true) => {}
                Some(false) => self.never_passes = true,
                None => self.mark_unproven(),
            }
            return;
        }
        if mentions(node, |trigger| trigger == Trigger::ComputerLevel) {
            // What kind of fight it is in, which the character's files don't say: worked out
            // for every answer, and the fight's to look up. What it reads beside who plays is
            // unknown where it decides, and never guessed.
            self.asks_who_plays = true;
            self.asks_what_kind_of_fight = true;
            self.unproven = true;
            self.roles = self.roles.and(RoleTruth::of(node));
            self.never_passes |= self.roles.never();
            return;
        }
        match opponent_state_test(node) {
            Some(Ok(test)) => {
                // Read, and left unproven as it was before it was read: nothing decides by it yet.
                self.unproven = true;
                if !self.opponent_states.add(&test) {
                    // More than is kept: left unknown, as what isn't read is.
                    self.mark_unproven();
                }
                return;
            }
            Some(Err(reason)) => self.opponent_states.note_unread(reason),
            None => {}
        }
        if let Some(test) = CountTest::of(node) {
            // Read, and left to the fight as what is asked of the opponent's state is: unproven
            // until the fight decides it, and not otherwise.
            self.count_tests.push(test);
            self.unproven = true;
            return;
        }
        if !self.add_understood(node, line_is_pure) {
            self.mark_unproven();
            self.reads_the_opponents_unseen |= reads_the_opponents_unseen(node);
            match VariableTest::of(node) {
                Some(test) => self.variable_tests.push(test),
                None => own_variables_in(node, &mut self.variables_read),
            }
            self.power_unread |= mentions(node, |trigger| trigger == Trigger::Power);
            // An explod asked for in a way that isn't read may be anything: half a motion,
            // one button of two. Only one asked not to be out is left at that.
            if mentions_an_explod(node) && !asks_for_no_explod(node) {
                self.explods.push(EXPLOD_NOT_READ);
            }
        }
    }

    /// Takes `node` in when it is one of the tests understood. False when it isn't.
    fn add_understood(&mut self, node: &Node, line_is_pure: bool) -> bool {
        if asks_only_about_the_opponents_state(node) {
            // Left to the fight: nothing here proves or rules it out.
            return true;
        }
        if asks_that_the_round_be_fought(node) {
            self.while_the_round_is_fought = true;
            return true;
        }
        // Control or anything else passes with control, whatever the rest is. A line that
        // changes something as it is worked out is left unread: what it writes happens
        // whichever way it comes out.
        if line_is_pure && control_or_something(node) {
            self.unread_without_control = true;
            return true;
        }
        if let Some((measure, distance)) = opponent_distance_between(node) {
            return self.add_distance(measure, Some(distance.least), Some(distance.most));
        }
        if let Some((helper, asked)) = asked_of_a_helper(node) {
            // Only its commands are read: anything else of a helper is the helper's.
            return match truth_test(asked) {
                Some((Trigger::Command { index, negated }, _, wanted)) => {
                    self.commands.push(CommandNeed {
                        name: index,
                        wanted: wanted != negated,
                    });
                    self.through_helpers.push(helper);
                    true
                }
                _ => false,
            };
        }
        if let Some((trigger, arguments, wanted)) = truth_test(node) {
            return self.add_truth(trigger, arguments, wanted);
        }
        if let Some(either) = state_types_either(node) {
            self.state_types = self.state_types.intersection(either);
            return true;
        }
        if let Some(ranges) = state_numbers(node) {
            return self.add_states(ranges);
        }
        let Node::Binary { operator, left, right } = node else {
            return false;
        };
        let (Some(trigger), Some(number)) = (plain_read(left), constant(right)) else {
            return false;
        };
        use BinaryOperator as Operator;
        match (trigger, operator) {
            (Trigger::Power, Operator::GreaterOrEqual) => self.least_power = self.least_power.max(number as i32),
            (Trigger::Power, Operator::Greater) => self.least_power = self.least_power.max(number as i32 + 1),
            (Trigger::Time, Operator::GreaterOrEqual) => self.least_time = self.least_time.max(number as i32),
            (Trigger::Time, Operator::Greater) => self.least_time = self.least_time.max(number as i32 + 1),
            (Trigger::OpponentBodyDistance(Axis::X) | Trigger::OpponentDistance(Axis::X), _) => {
                let measure = measure_of(trigger);
                return match operator {
                    Operator::Less | Operator::LessOrEqual => self.add_distance(measure, None, Some(number)),
                    Operator::Greater | Operator::GreaterOrEqual => self.add_distance(measure, Some(number), None),
                    _ => false,
                };
            }
            _ => return false,
        }
        true
    }

    /// A trigger wanted true or false by itself.
    fn add_truth(&mut self, trigger: Trigger, arguments: &[Node], wanted: bool) -> bool {
        match trigger {
            Trigger::Command { index, negated } => self.commands.push(CommandNeed {
                name: index,
                wanted: wanted != negated,
            }),
            Trigger::StateType { value, negated } => {
                let named = StateTypes::only(value);
                let allowed = if wanted != negated { named } else { named.inverse() };
                self.state_types = self.state_types.intersection(allowed);
            }
            Trigger::Control => match self.control {
                Some(already) if already != wanted => self.never_passes = true,
                _ => self.control = Some(wanted),
            },
            Trigger::MoveContact | Trigger::MoveHit | Trigger::MoveGuarded if wanted => self.after_contact = true,
            Trigger::Variable if wanted => match arguments.first().and_then(constant) {
                Some(number) => self.flags.push(number as i32),
                None => return false,
            },
            // `NumExplod` without an id counts every explod, which is written as an id
            // under 0.
            Trigger::ExplodCount if wanted => match arguments.first().and_then(id_asked) {
                Some(id) if id >= 0 => self.explods.push(id),
                _ => return false,
            },
            // What is asked of the opponent's state is left to the fight: nothing here proves it.
            Trigger::OpponentStateType { .. } | Trigger::OpponentMoveType { .. } => {}
            _ => return false,
        }
        true
    }

    /// State numbers the player has to be in, or out of.
    fn add_states(&mut self, ranges: StateNumbers) -> bool {
        if ranges.negated {
            self.not_in_states.extend(ranges.ranges);
        } else if self.in_states.is_empty() {
            self.in_states = ranges.ranges;
        } else {
            // In one list and in another: only what both hold.
            let kept: Vec<StateRange> = self
                .in_states
                .iter()
                .flat_map(|mine| {
                    ranges.ranges.iter().filter_map(|theirs| {
                        let low = mine.low.max(theirs.low);
                        let high = mine.high.min(theirs.high);
                        (low <= high).then_some(StateRange { low, high })
                    })
                })
                .collect();
            if kept.is_empty() {
                self.never_passes = true;
            }
            self.in_states = kept;
        }
        true
    }
}

/// `node` added to each of `ways`. A line that offers one command or another makes two ways
/// of each. `line_is_pure` says whether the line `node` is part of changes nothing; `cut` is
/// set when ways are left out for there being too many.
fn add_to_each(ways: Vec<Requirements>, node: &Node, line_is_pure: bool, cut: &mut bool) -> Vec<Requirements> {
    match node {
        Node::Binary {
            operator: BinaryOperator::LogicalAnd,
            left,
            right,
        } => {
            let left_added = add_to_each(ways, left, line_is_pure, cut);
            add_to_each(left_added, right, line_is_pure, cut)
        }
        Node::Binary {
            operator: BinaryOperator::LogicalOr,
            left,
            right,
        } if (mentions_a_command(node) || mentions_an_explod(node)) && state_numbers(node).is_none() => {
            let mut either = add_to_each(ways.clone(), left, line_is_pure, cut);
            either.extend(add_to_each(ways, right, line_is_pure, cut));
            *cut |= either.len() > MOST_WAYS;
            either.truncate(MOST_WAYS);
            either
        }
        _ => {
            let mut ways = ways;
            for way in &mut ways {
                way.add(node, line_is_pure);
            }
            ways
        }
    }
}

/// Whether any read of `node` is one `wanted` says yes to.
pub(crate) fn mentions(node: &Node, wanted: impl Fn(Trigger) -> bool + Copy) -> bool {
    match node {
        Node::Int(_) | Node::Float(_) => false,
        Node::Unary { operand, .. } => mentions(operand, wanted),
        Node::Binary { left, right, .. } => mentions(left, wanted) || mentions(right, wanted),
        Node::Interval { value, low, high, .. } => {
            mentions(value, wanted) || mentions(low, wanted) || mentions(high, wanted)
        }
        Node::Assign { index, value, .. } => mentions(index, wanted) || mentions(value, wanted),
        Node::Read { trigger, arguments } => {
            wanted(*trigger) || arguments.iter().any(|argument| mentions(argument, wanted))
        }
        Node::Math { arguments, .. } => arguments.iter().any(|argument| mentions(argument, wanted)),
        Node::IfElse {
            condition,
            when_true,
            when_false,
        }
        | Node::Cond {
            condition,
            when_true,
            when_false,
        } => mentions(condition, wanted) || mentions(when_true, wanted) || mentions(when_false, wanted),
        Node::Redirected { argument, read, .. } => {
            argument.as_deref().is_some_and(|argument| mentions(argument, wanted)) || mentions(read, wanted)
        }
    }
}

/// Whether `node` is tests of the opponent's state type and move type, joined by `&&`, `||`
/// and `!`, and nothing else.
fn asks_only_about_the_opponents_state(node: &Node) -> bool {
    match node {
        Node::Read { trigger, .. } => matches!(
            trigger,
            Trigger::OpponentStateType { .. } | Trigger::OpponentMoveType { .. }
        ),
        Node::Unary {
            operator: UnaryOperator::LogicalNot,
            operand,
        } => asks_only_about_the_opponents_state(operand),
        Node::Binary {
            operator: BinaryOperator::LogicalAnd | BinaryOperator::LogicalOr,
            left,
            right,
        } => asks_only_about_the_opponents_state(left) && asks_only_about_the_opponents_state(right),
        _ => false,
    }
}

/// Whether `node` is `RoundState = 2`.
fn asks_that_the_round_be_fought(node: &Node) -> bool {
    let Node::Binary {
        operator: BinaryOperator::Equal,
        left,
        right,
    } = node
    else {
        return false;
    };
    plain_read(left) == Some(Trigger::RoundState) && constant(right) == Some(ROUND_FOUGHT)
}

/// Whether `node` is alternatives joined by `||` of which one is having control: `ctrl ||
/// stateno = 100`, `ctrl = 1 || var(3) || time > 10`.
fn control_or_something(node: &Node) -> bool {
    let Node::Binary {
        operator: BinaryOperator::LogicalOr,
        left,
        right,
    } = node
    else {
        return false;
    };
    let is_control = |side: &Node| matches!(truth_test(side), Some((Trigger::Control, _, true)));
    is_control(left) || is_control(right) || control_or_something(left) || control_or_something(right)
}

/// How a trigger of the opponent's horizontal distance measures it.
fn measure_of(trigger: Trigger) -> DistanceMeasure {
    match trigger {
        Trigger::OpponentDistance(_) => DistanceMeasure::BetweenAxes,
        _ => DistanceMeasure::BetweenBodies,
    }
}

/// The least and the most of a distance between two numbers.
struct DistanceBetween {
    least: f32,
    most: f32,
}

/// `p2bodydist X = [a, b]` or `p2dist X = (a, b]`, or with any other brackets: how it is
/// measured, and its bounds. Whether a bracket leaves its bound out isn't kept: a distance
/// that near a bound settles nothing for whoever reads it. `!=` asks for one side or the
/// other, which is not read.
fn opponent_distance_between(node: &Node) -> Option<(DistanceMeasure, DistanceBetween)> {
    let Node::Interval {
        value,
        low,
        high,
        negated: false,
        ..
    } = node
    else {
        return None;
    };
    let trigger = plain_read(value)?;
    if !matches!(
        trigger,
        Trigger::OpponentBodyDistance(Axis::X) | Trigger::OpponentDistance(Axis::X)
    ) {
        return None;
    }
    let distance = DistanceBetween {
        least: constant(low)?,
        most: constant(high)?,
    };
    Some((measure_of(trigger), distance))
}

/// Whether `node` reads, of an enemy, what the screen doesn't show of it: a variable of any kind,
/// or whether a command of its is true.
fn reads_the_opponents_unseen(node: &Node) -> bool {
    let unseen = |trigger: Trigger| {
        matches!(
            trigger,
            Trigger::Variable
                | Trigger::FloatVariable
                | Trigger::SystemVariable
                | Trigger::SystemFloatVariable
                | Trigger::Command { .. }
        )
    };
    match node {
        Node::Redirected {
            redirection: Redirection::Enemy | Redirection::EnemyNear,
            read,
            ..
        } => mentions(read, unseen),
        Node::Redirected { argument, read, .. } => {
            argument.as_deref().is_some_and(reads_the_opponents_unseen) || reads_the_opponents_unseen(read)
        }
        Node::Int(_) | Node::Float(_) => false,
        Node::Unary { operand, .. } => reads_the_opponents_unseen(operand),
        Node::Binary { left, right, .. } => reads_the_opponents_unseen(left) || reads_the_opponents_unseen(right),
        Node::Interval { value, low, high, .. } => {
            [value, low, high].iter().any(|part| reads_the_opponents_unseen(part))
        }
        Node::Assign { index, value, .. } => reads_the_opponents_unseen(index) || reads_the_opponents_unseen(value),
        Node::Read { arguments, .. } | Node::Math { arguments, .. } => arguments.iter().any(reads_the_opponents_unseen),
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
            .any(|part| reads_the_opponents_unseen(part)),
    }
}

/// Puts in `found` every variable of its own player's that `node` reads by a written index, each
/// once. One whose index is worked out as the fight runs is no link to who plays that can be
/// shown: it is left unread, as anything else of its own player's that isn't read. What it reads
/// of another player is that player's.
pub(crate) fn own_variables_in(node: &Node, found: &mut Vec<OwnVariable>) {
    let parts: Vec<&Node> = match node {
        Node::Int(_) | Node::Float(_) => Vec::new(),
        Node::Read { trigger, arguments } => {
            let kind = match trigger {
                Trigger::Variable => Some(VariableKind::Int),
                Trigger::FloatVariable => Some(VariableKind::Float),
                Trigger::SystemVariable => Some(VariableKind::SystemInt),
                Trigger::SystemFloatVariable => Some(VariableKind::SystemFloat),
                _ => None,
            };
            if let Some(kind) = kind {
                if let Some(index) = arguments.first().and_then(constant).and_then(whole) {
                    let variable = OwnVariable { kind, index };
                    if !found.contains(&variable) {
                        found.push(variable);
                    }
                }
            }
            arguments.iter().collect()
        }
        Node::Math { arguments, .. } => arguments.iter().collect(),
        Node::Unary { operand, .. } => vec![operand],
        Node::Binary { left, right, .. } => vec![left, right],
        Node::Interval { value, low, high, .. } => vec![value, low, high],
        Node::Assign { index, value, .. } => vec![index, value],
        Node::IfElse {
            condition,
            when_true,
            when_false,
        }
        | Node::Cond {
            condition,
            when_true,
            when_false,
        } => vec![condition, when_true, when_false],
        // What is asked of another player reads that player's; only what picks it is its own.
        Node::Redirected { argument, .. } => argument.iter().map(|argument| argument.as_ref()).collect(),
    };
    for part in parts {
        own_variables_in(part, found);
    }
}

pub(crate) fn mentions_a_command(node: &Node) -> bool {
    mentions(node, |trigger| matches!(trigger, Trigger::Command { .. }))
}

fn mentions_an_explod(node: &Node) -> bool {
    mentions(node, |trigger| trigger == Trigger::ExplodCount)
}

/// Whether `node` is `!NumExplod(id)`, of its player's or of another's: an explod asked not
/// to be out.
fn asks_for_no_explod(node: &Node) -> bool {
    let Node::Unary {
        operator: UnaryOperator::LogicalNot,
        operand,
    } = node
    else {
        return false;
    };
    let read = match operand.as_ref() {
        Node::Redirected { read, .. } => read.as_ref(),
        read => read,
    };
    plain_read(read) == Some(Trigger::ExplodCount)
}

/// Whether `node` asks about any explod of its player's but the one with `id`, in whatever
/// way it is counted or compared.
pub(crate) fn asks_about_another_explod(node: &Node, id: i32) -> bool {
    let recurse = |node: &Node| asks_about_another_explod(node, id);
    match node {
        Node::Int(_) | Node::Float(_) => false,
        Node::Read {
            trigger: Trigger::ExplodCount,
            arguments,
        } => arguments.first().and_then(id_asked) != Some(id),
        Node::Read { arguments, .. } | Node::Math { arguments, .. } => arguments.iter().any(recurse),
        Node::Unary { operand, .. } => recurse(operand),
        Node::Binary { left, right, .. } => recurse(left) || recurse(right),
        Node::Interval { value, low, high, .. } => recurse(value) || recurse(low) || recurse(high),
        Node::Assign { index, value, .. } => recurse(index) || recurse(value),
        Node::IfElse {
            condition,
            when_true,
            when_false,
        }
        | Node::Cond {
            condition,
            when_true,
            when_false,
        } => recurse(condition) || recurse(when_true) || recurse(when_false),
        // Another player's explods are that player's: not understood, and no step of this one.
        Node::Redirected { .. } => false,
    }
}

/// `Helper(id), something`, with the id written as a number: the id, and what is asked.
fn asked_of_a_helper(node: &Node) -> Option<(i32, &Node)> {
    let Node::Redirected {
        redirection: Redirection::Helper,
        argument: Some(id),
        read,
    } = node
    else {
        return None;
    };
    Some((whole_id(id)?, read))
}

/// A number written as one, worked out as the fight works it out: whole numbers stay whole
/// numbers, which a 32-bit float can't promise past 2^24, where ids that differ by less than
/// its step would be read as one. Characters number explods past 90,000,000.
pub(crate) fn constant_value(node: &Node) -> Option<Value> {
    let value = match node {
        Node::Int(value) => Value::Int(*value),
        Node::Float(value) => Value::Float(*value),
        Node::Unary {
            operator: operator @ UnaryOperator::Negate,
            operand,
        } => operator.apply(constant_value(operand)?),
        Node::Binary {
            operator:
                operator @ (BinaryOperator::Add
                | BinaryOperator::Subtract
                | BinaryOperator::Multiply
                | BinaryOperator::Divide),
            left,
            right,
        } => operator.apply(constant_value(left)?, constant_value(right)?),
        _ => return None,
    };
    (!value.is_bottom()).then_some(value)
}

/// The id of an explod or a helper written as a whole number, exactly. One with a fraction is
/// none.
pub(crate) fn whole_id(node: &Node) -> Option<i32> {
    match constant_value(node)? {
        Value::Int(id) => Some(id),
        Value::Float(id) => whole(id),
        Value::Bottom => None,
    }
}

/// The id a trigger asks about, written as a number: as the fight reads it, whole numbers
/// exactly and a fraction cut off.
fn id_asked(node: &Node) -> Option<i32> {
    constant_value(node).map(Value::to_int)
}

/// A number written as one, with or without a sign, or worked out of numbers as the fight works
/// it out ([`constant_value`]): `3 / 2` is 1, as whole numbers divide. One the fight can't work
/// out is none.
pub(crate) fn constant(node: &Node) -> Option<f32> {
    constant_value(node).map(Value::to_float)
}

/// The trigger of a read of the player's own, with nothing in front of it.
fn plain_read(node: &Node) -> Option<Trigger> {
    match node {
        Node::Read { trigger, .. } => Some(*trigger),
        _ => None,
    }
}

/// A read wanted true or false by itself: `ctrl`, `!ctrl`, `ctrl = 1`, `ctrl = 0`, `ctrl != 0`.
fn truth_test(node: &Node) -> Option<(Trigger, &[Node], bool)> {
    match node {
        Node::Read { trigger, arguments } => Some((*trigger, arguments, true)),
        Node::Unary {
            operator: UnaryOperator::LogicalNot,
            operand,
        } => truth_test(operand).map(|(trigger, arguments, wanted)| (trigger, arguments, !wanted)),
        Node::Binary { operator, left, right } => {
            let Node::Read { trigger, arguments } = left.as_ref() else {
                return None;
            };
            let counts = *trigger == Trigger::ExplodCount;
            if !answers_yes_or_no(*trigger) && !counts {
                return None;
            }
            let number = constant(right)?;
            let wanted = match (operator, number == 0.0, number == 1.0) {
                (BinaryOperator::Equal, true, _) => false,
                (BinaryOperator::NotEqual, true, _) => true,
                (BinaryOperator::Greater, true, _) => true,
                // A count may be more than 1: only a yes or a no is told by a 1.
                (BinaryOperator::Equal, _, true) if !counts => true,
                (BinaryOperator::NotEqual, _, true) if !counts => false,
                _ => return None,
            };
            Some((*trigger, arguments, wanted))
        }
        _ => None,
    }
}

/// The state types the player may be in, when `node` is tests of its own state type joined by
/// `||`: `statetype = S || statetype = A` lets it stand or be in the air. `None` for anything
/// else.
fn state_types_either(node: &Node) -> Option<StateTypes> {
    let Node::Binary {
        operator: BinaryOperator::LogicalOr,
        left,
        right,
    } = node
    else {
        return state_type_test(node);
    };
    Some(state_types_either(left)?.union(state_types_either(right)?))
}

/// The state types one test of the player's own state type lets it be in.
pub(crate) fn state_type_test(node: &Node) -> Option<StateTypes> {
    match truth_test(node)? {
        (Trigger::StateType { value, negated }, _, wanted) => {
            let named = StateTypes::only(value);
            Some(if wanted != negated { named } else { named.inverse() })
        }
        _ => None,
    }
}

/// Triggers that answer 1 or 0, so comparing them with either says which is wanted.
fn answers_yes_or_no(trigger: Trigger) -> bool {
    matches!(
        trigger,
        Trigger::Control | Trigger::MoveContact | Trigger::MoveHit | Trigger::MoveGuarded
    )
}

/// State numbers a test names, and whether it wants the player out of them.
pub(crate) struct StateNumbers {
    pub ranges: Vec<StateRange>,
    pub negated: bool,
}

/// `stateno = 200`, `stateno != 200`, `stateno = [200, 299]`, and any of the first and last
/// joined by `||`.
pub(crate) fn state_numbers(node: &Node) -> Option<StateNumbers> {
    match node {
        Node::Binary {
            operator: BinaryOperator::LogicalOr,
            left,
            right,
        } => {
            let (mut left, right) = (state_numbers(left)?, state_numbers(right)?);
            if left.negated || right.negated {
                return None;
            }
            left.ranges.extend(right.ranges);
            Some(left)
        }
        Node::Binary { operator, left, right } => {
            if plain_read(left) != Some(Trigger::StateNumber) {
                return None;
            }
            let number = whole(constant(right)?)?;
            let negated = match operator {
                BinaryOperator::Equal => false,
                BinaryOperator::NotEqual => true,
                _ => return None,
            };
            Some(StateNumbers {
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
            if plain_read(value) != Some(Trigger::StateNumber) {
                return None;
            }
            let low = whole(constant(low)?)?.checked_add(*low_open as i32)?;
            let high = whole(constant(high)?)?.checked_sub(*high_open as i32)?;
            Some(StateNumbers {
                ranges: vec![StateRange { low, high }],
                negated: *negated,
            })
        }
        _ => None,
    }
}

/// A number with no fraction, as a state's is.
pub(crate) fn whole(number: f32) -> Option<i32> {
    (number.fract() == 0.0).then_some(number as i32)
}

/// What a test that asks about `AILevel` comes to for a player the fight answers 0 for, when
/// the way it is written says: `AILevel = 0` passes and `AILevel > 0` never does. The reading
/// of a character's own markers asks it too.
pub(crate) fn truth_for_a_person(node: &Node) -> Option<bool> {
    value_for_a_person(node).map(|value| value != 0.0)
}

fn value_for_a_person(node: &Node) -> Option<f32> {
    let truth = |value: bool| Some(value as i32 as f32);
    match node {
        Node::Read {
            trigger: Trigger::AiLevel,
            ..
        } => Some(0.0),
        Node::Int(_) | Node::Float(_) => constant(node),
        Node::Unary {
            operator: UnaryOperator::LogicalNot,
            operand,
        } => truth(value_for_a_person(operand)? == 0.0),
        Node::Binary { operator, left, right } => {
            let (left, right) = (value_for_a_person(left), value_for_a_person(right));
            use BinaryOperator as Operator;
            match operator {
                // One side is enough to settle these, whatever the other reads.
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
                        _ => None,
                    }
                }
            }
        }
        _ => None,
    }
}
